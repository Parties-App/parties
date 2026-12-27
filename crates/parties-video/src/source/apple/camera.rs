//! A camera through AVFoundation: of a Mac the one in it, one on a cable, or
//! a phone the system offers as one; of a phone the one at the front, the
//! one at the back, and one on a cable.
//!
//! The mode is chosen as on Windows
//! ([`choose_camera_mode`](crate::source::camera_format::choose_camera_mode)),
//! and the system hands out NV12 at the size of the mode. The scaler of
//! [`transfer`](super::transfer) makes it smaller where a share is smaller.
//! A picture whose colours are not of BT.709, or with an odd side, is
//! written anew first: the encoder says of all it encodes that it is of
//! BT.709. Any other goes to the encoder in the buffer of the camera.
//!
//! # What the two systems do differently
//!
//! It is in a module of each, `macos` and `ios`, used here as `system`:
//! which kinds of cameras there are, which of them are offered and with which
//! modes, what is asked of the pictures, what a refusal means, and what is attached to a session. On a phone that is the
//! turning of the picture, and the notifications by which the system says
//! that it stopped the camera and why.
//!
//! # The permission
//!
//! The system asks the user the first time a camera is opened, and the
//! opening waits for the answer, at most [`ANSWER_OF_USER`]. Listing the
//! cameras and their modes opens none and asks nothing.
//!
//! The system ends a program that opens a camera without having said in its
//! `Info.plist` what for. A bare executable has said nothing, and is
//! refused here.
//!
//! # The pictures that are held
//!
//! The buffers are of a pool of the camera, which gives no picture while all
//! of them are held. This holds one, the newest; the pipeline holds the one
//! that waits for the encoder, the one in it and the one it may send again,
//! and the preview copies. The queue of the system waits for none of them.

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "macos")]
mod macos;
mod modes;

use core::time::Duration;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Instant;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceDiscoverySession,
    AVCaptureDeviceInput, AVCaptureDevicePosition, AVCaptureOutput, AVCaptureSession,
    AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaType,
    AVMediaTypeVideo,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{
    NSArray, NSBundle, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString,
    ns_string,
};
use parties_encdec::backends::video_toolbox::CoreVideoBuffer;

#[cfg(target_os = "ios")]
use self::ios as system;
#[cfg(target_os = "macos")]
use self::macos as system;
use self::modes::{holds, modes};
use super::inbox::{Drawn, Inbox};
use super::picture::{captured, made_at_us};
use super::transfer::Converter;
use crate::source::camera_format::{CameraMode, choose_camera_mode};
use crate::source::targets::{CameraDevice, CameraTarget};
use crate::source::{
    CapturedFrame, FrameDetail, SourceError, SourceKind, SourceRequest, VideoSource,
};

/// The box when the pipeline gives none: 720p.
const DEFAULT_CAMERA_BOX: (u32, u32) = (1280, 720);

/// How long a camera that is being opened waits for the user to answer the
/// question of the system.
pub const ANSWER_OF_USER: Duration = Duration::from_secs(60);

/// How often the source looks whether its camera is still there, and how it
/// is held.
const LOOK_EVERY: Duration = Duration::from_millis(250);

const NOT_ALLOWED: SourceError = SourceError::NotAllowed(SourceKind::Camera);

fn video() -> Result<&'static AVMediaType, SourceError> {
    // SAFETY: a constant of the system.
    #[allow(unsafe_code)]
    unsafe { AVMediaTypeVideo }.ok_or(SourceError::Unavailable("no AVFoundation"))
}

fn failure(operation: &'static str, error: &NSError) -> SourceError {
    system::known(error).unwrap_or(SourceError::Platform {
        operation,
        code: error.code() as i64,
    })
}

/// The cameras there are.
fn devices() -> Result<Vec<Retained<AVCaptureDevice>>, SourceError> {
    let kinds: Vec<_> = system::kinds()
        .iter()
        .map(|kind| NSString::from_str(kind))
        .collect();
    // SAFETY: kinds this system knows, and the medium they are of.
    #[allow(unsafe_code)]
    let found = unsafe {
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &NSArray::from_retained_slice(&kinds),
            Some(video()?),
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    };
    Ok(found.to_vec())
}

/// What the system knows `device` by, and what it calls it.
fn named(device: &AVCaptureDevice) -> (String, String) {
    // SAFETY: getters without arguments.
    #[allow(unsafe_code)]
    let (id, name) = unsafe { (device.uniqueID(), device.localizedName()) };
    (id.to_string(), name.to_string())
}

/// The cameras that are offered, each with the side of the device it is on.
/// None is opened, and their modes are not read.
///
/// # Errors
///
/// [`SourceError::Unavailable`] where the system has no AVFoundation.
pub fn targets() -> Result<Vec<CameraTarget>, SourceError> {
    Ok(system::offered(devices()?)
        .into_iter()
        .map(|(device, side)| {
            let (id, name) = named(&device);
            CameraTarget { id, name, side }
        })
        .collect())
}

/// The cameras that are offered, with the modes of each. None is opened.
///
/// # Errors
///
/// [`SourceError::Unavailable`] where the system has no AVFoundation.
pub fn cameras() -> Result<Vec<CameraDevice>, SourceError> {
    Ok(system::offered(devices()?)
        .into_iter()
        .map(|(device, _)| {
            let (id, name) = named(&device);
            let modes = system::offered_modes(modes(&device))
                .into_iter()
                .map(|mode| mode.mode)
                .collect();
            CameraDevice { id, name, modes }
        })
        .collect())
}

/// Whether the user lets the program use a camera, asking them when they
/// never were.
fn allowed() -> Result<(), SourceError> {
    let kind = video()?;
    // SAFETY: the medium is one the method takes.
    #[allow(unsafe_code)]
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(kind) };
    let said_what_for = NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("NSCameraUsageDescription"))
        .is_some();
    if !said_what_for {
        tracing::warn!("a program outside its application bundle opens no camera");
        return Err(NOT_ALLOWED);
    }
    if status == AVAuthorizationStatus::Authorized {
        return Ok(());
    }
    if status != AVAuthorizationStatus::NotDetermined {
        return Err(system::refused(status));
    }
    let (say, answer) = mpsc::sync_channel(1);
    let answered = RcBlock::new(move |granted: Bool| {
        let _ = say.try_send(granted.as_bool());
    });
    // SAFETY: the block takes the one argument the method gives it; the
    // system keeps its own reference to it until it has called it.
    #[allow(unsafe_code)]
    unsafe {
        AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &answered);
    }
    match answer.recv_timeout(ANSWER_OF_USER) {
        Ok(true) => Ok(()),
        _ => Err(NOT_ALLOWED),
    }
}

define_class!(
    // SAFETY: the superclass has no requirements of its own, and the class
    // has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "PartiesCameraOutput"]
    #[ivars = Arc<Inbox<CoreVideoBuffer>>]
    struct Output;

    // SAFETY: the protocol asks for nothing more than an object.
    unsafe impl NSObjectProtocol for Output {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Output {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn took(
            &self,
            _output: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            // SAFETY: a getter of a live sample.
            #[allow(unsafe_code)]
            let Some(buffer) = (unsafe { sample.image_buffer() }) else {
                return;
            };
            self.ivars().put(Drawn {
                buffer: CoreVideoBuffer::new(buffer),
                at_us: made_at_us(sample),
                changed: None,
            });
        }
    }
);

impl Output {
    fn new(inbox: Arc<Inbox<CoreVideoBuffer>>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(inbox);
        // SAFETY: the initializer of NSObject.
        #[allow(unsafe_code)]
        unsafe {
            msg_send![super(this), init]
        }
    }
}

/// A camera that runs. Dropping it turns the camera off.
struct Running {
    session: Retained<AVCaptureSession>,
    device: Retained<AVCaptureDevice>,
    /// The output of the session holds its delegate weakly.
    _output: Retained<Output>,
    attached: system::Attached,
    looked: Instant,
}

impl Running {
    /// Whether the camera is there and gives pictures. A session that met an
    /// error, or that the system interrupted, has stopped.
    fn runs(&self) -> bool {
        // SAFETY: a getter without arguments.
        #[allow(unsafe_code)]
        let running = unsafe { self.session.isRunning() };
        self.is_there() && running
    }

    fn is_there(&self) -> bool {
        // SAFETY: a getter without arguments.
        #[allow(unsafe_code)]
        unsafe {
            self.device.isConnected()
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: a live session; it has stopped when the call returns.
        #[allow(unsafe_code)]
        unsafe {
            self.session.stopRunning();
        }
    }
}

/// A camera as a source. See the [module documentation](self).
pub struct CameraSource {
    id: String,
    inbox: Arc<Inbox<CoreVideoBuffer>>,
    running: Option<Running>,
    converter: Option<Converter>,
    detail: FrameDetail,
}

// SAFETY: the objects of AVFoundation may be used from any thread; the
// thread that owns the source is the only one that calls them here.
#[allow(unsafe_code)]
unsafe impl Send for CameraSource {}

impl core::fmt::Debug for CameraSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CameraSource")
            .field("running", &self.running.is_some())
            .finish_non_exhaustive()
    }
}

impl CameraSource {
    /// A source for the camera `id` ([`CameraDevice::id`]). It is not
    /// opened before it is started.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            inbox: Arc::default(),
            running: None,
            converter: None,
            detail: FrameDetail::default(),
        }
    }

    fn open(&self, request: &SourceRequest) -> Result<Running, SourceError> {
        let device = devices()?
            .into_iter()
            .find(|device| named(device).0 == self.id)
            .ok_or(SourceError::Closed(SourceKind::Camera))?;
        allowed()?;
        let modes = system::offered_modes(modes(&device));
        let (width, height) = request.max_size.unwrap_or(DEFAULT_CAMERA_BOX);
        let offered: Vec<CameraMode> = modes.iter().map(|mode| mode.mode).collect();
        let chosen = choose_camera_mode(&offered, width, height, request.fps)
            .and_then(|chosen| modes.get(chosen))
            .ok_or(SourceError::Unavailable("the camera offers no usable mode"))?;

        let output = Output::new(Arc::clone(&self.inbox));
        let queue = DispatchQueue::new("parties.camera", None);
        // SAFETY: live objects; what is added to the session was asked for
        // before; the settings have only keys the output takes on this
        // system, with what they ask for; the delegate lives as long as the
        // session, and its method may be called on the queue, which is a
        // serial one.
        #[allow(unsafe_code)]
        let (session, pictures) = unsafe {
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
                .map_err(|error| failure("AVCaptureDeviceInput", &error))?;
            let pictures = AVCaptureVideoDataOutput::new();
            pictures.setVideoSettings(Some(&settings()));
            pictures.setAlwaysDiscardsLateVideoFrames(true);
            pictures.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*output)),
                Some(&queue),
            );
            let session = AVCaptureSession::new();
            if !session.canAddInput(&input) || !session.canAddOutput(&pictures) {
                return Err(SourceError::Unavailable("the camera cannot be captured"));
            }
            session.addInput(&input);
            session.addOutput(&pictures);
            (session, pictures)
        };
        let attached = system::Attached::new(&session, &pictures, &device, &self.inbox)?;
        // From here on a camera that was started is stopped again.
        let mut running = Running {
            session,
            device,
            _output: output,
            attached,
            looked: Instant::now(),
        };
        // SAFETY: the format and the range are the device's own and belong
        // together, and the duration is one of the range. The device stays
        // locked until it runs: the session would choose a mode of its own.
        #[allow(unsafe_code)]
        unsafe {
            let device = &running.device;
            device
                .lockForConfiguration()
                .map_err(|error| failure("lockForConfiguration", &error))?;
            device.setActiveFormat(&chosen.format);
            let range = &chosen.range;
            let every = if holds(range.minFrameRate(), range.maxFrameRate(), request.fps) {
                CMTime::new(1, request.fps as i32)
            } else {
                range.minFrameDuration()
            };
            device.setActiveVideoMinFrameDuration(every);
            device.setActiveVideoMaxFrameDuration(every);
            running.attached.keep_upright();
            running.session.startRunning();
            device.unlockForConfiguration();
        }
        if !running.runs() {
            return Err(self.stopped(SourceError::Unavailable("the camera did not start")));
        }
        tracing::info!(mode = ?chosen.mode, "the camera runs");
        Ok(running)
    }

    /// Why the camera does not run: what the system said of it, or `else_why`
    /// when it says nothing.
    fn stopped(&self, else_why: SourceError) -> SourceError {
        self.inbox
            .why_ended(system::WORD_WITHIN)
            .unwrap_or(else_why)
    }

    /// Looks at the camera when it is time to.
    fn look(&mut self) -> Result<(), SourceError> {
        const GONE: SourceError = SourceError::Closed(SourceKind::Camera);
        let running = self.running.as_mut().ok_or(GONE)?;
        if running.looked.elapsed() < LOOK_EVERY {
            return Ok(());
        }
        running.looked = Instant::now();
        if running.runs() {
            running.attached.keep_upright();
            return Ok(());
        }
        // Whoever asked for a picture is told at once if the system says
        // meanwhile that it stopped the camera: the inbox has the reason.
        if running.is_there() && running.attached.is_turning() {
            tracing::info!("the camera stands still while its picture is turned");
            return Ok(());
        }
        Err(self.stopped(GONE))
    }

    /// `buffer`, in the colours and with the even sides the encoder takes.
    fn encodable(&mut self, buffer: CoreVideoBuffer) -> Result<CoreVideoBuffer, SourceError> {
        let (width, height) = buffer.size();
        if buffer.is_bt709() && width.is_multiple_of(2) && height.is_multiple_of(2) {
            return Ok(buffer);
        }
        if self.converter.is_none() {
            self.converter = Some(Converter::new()?);
        }
        let converter = self
            .converter
            .as_mut()
            .ok_or(SourceError::Unavailable("no converter"))?;
        converter.convert(&buffer, (width & !1, height & !1))
    }
}

/// What the pictures are asked for as: NV12, which the encoder reads, and
/// where the system takes a word about it, NV12 that Metal reads too.
fn settings() -> Retained<NSDictionary<NSString, AnyObject>> {
    let name = |key: &CFString| NSString::from_str(&key.to_string());
    // SAFETY: constants of CoreVideo.
    #[allow(unsafe_code)]
    let (format, metal) = unsafe {
        (
            name(kCVPixelBufferPixelFormatTypeKey),
            name(kCVPixelBufferMetalCompatibilityKey),
        )
    };
    let nv12 = NSNumber::new_u32(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
    let yes = NSNumber::new_bool(true);
    let keys = [&*format, &*metal];
    let values: [&AnyObject; 2] = [&nv12, &yes];
    let asked = if system::ASKS_FOR_METAL { 2 } else { 1 };
    NSDictionary::from_slices(&keys[..asked], &values[..asked])
}

impl VideoSource for CameraSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        self.stop();
        // What the system still says of the run before goes nowhere.
        self.inbox = Arc::default();
        self.running = Some(self.open(request)?);
        Ok(())
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        self.look()?;
        let Some((buffer, detail)) = self.inbox.take(timeout.min(LOOK_EVERY))? else {
            return Ok(None);
        };
        self.detail = detail;
        Ok(Some(captured(self.encodable(buffer)?)))
    }

    fn last_frame_detail(&self) -> FrameDetail {
        self.detail
    }

    fn stop(&mut self) {
        self.running = None;
        self.inbox.clear();
        self.detail = FrameDetail::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cameras_are_listed_without_opening_one() {
        for camera in cameras().expect("a list") {
            assert!(!camera.id.is_empty());
            assert!(!camera.modes.is_empty(), "a camera without modes");
        }
        assert_eq!(
            targets().expect("a list").len(),
            cameras().expect("a list").len()
        );
    }

    #[test]
    fn a_program_that_never_said_what_for_opens_no_camera() {
        // A test is no application bundle: nobody is asked.
        assert_eq!(allowed(), Err(NOT_ALLOWED));
    }

    #[test]
    fn a_camera_that_is_not_there_is_closed() {
        let mut source = CameraSource::new("no such camera");
        let request = SourceRequest {
            fps: 30,
            max_size: None,
        };
        let gone = SourceError::Closed(SourceKind::Camera);
        assert_eq!(source.start(&request), Err(gone.clone()));
        assert_eq!(source.next_frame(Duration::ZERO).err(), Some(gone));
    }
}
