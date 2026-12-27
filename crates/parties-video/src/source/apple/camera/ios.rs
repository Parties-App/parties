//! What the cameras of a phone have to themselves: they are on a side of it,
//! are turned with it, and are taken away when the application is not in
//! front. The rules are in the modules `offered`, `reasons` and `upright`,
//! which are tested without a phone; here they are given to the system.
//!
//! Nothing here needs the main thread or a view. What the system tells about
//! a session it tells on a thread of its own choice.

use core::ptr::NonNull;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDevicePosition,
    AVCaptureDeviceRotationCoordinator, AVCaptureSession, AVCaptureSessionErrorKey,
    AVCaptureSessionInterruptionReasonKey, AVCaptureSessionRuntimeErrorNotification,
    AVCaptureSessionWasInterruptedNotification, AVCaptureVideoDataOutput,
};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSNumber, NSString};
use parties_encdec::backends::video_toolbox::CoreVideoBuffer;

use super::modes::Mode;
use super::{failure, video};
use crate::source::apple::inbox::Inbox;
use crate::source::apple::{offered, reasons, upright};
use crate::source::targets::CameraSide;
use crate::source::{SourceError, SourceKind};

/// How long a session that stands still is waited for to say why. The
/// notification comes on another thread, and which is first is not said.
pub(super) const WORD_WITHIN: Duration = Duration::from_millis(500);

/// Whether the pictures are asked for as ones Metal can read. The header of
/// `videoSettings` names the keys a phone takes: the format of the pixels,
/// the width and the height, and not this one. Nothing here gives a picture
/// of the camera to Metal: VideoToolbox reads it, to encode it and to make
/// the small copy the window draws.
pub(super) const ASKS_FOR_METAL: bool = false;

/// The kinds of cameras that are looked for: the wide one of each side, not
/// the other lenses of the back and not the ones the system makes of
/// several, and one on a cable.
pub(super) const fn kinds() -> &'static [&'static str] {
    &[
        "AVCaptureDeviceTypeBuiltInWideAngleCamera",
        "AVCaptureDeviceTypeExternal",
    ]
}

/// The cameras of `devices` a user is offered, and the side of each.
pub(super) fn offered(
    devices: Vec<Retained<AVCaptureDevice>>,
) -> Vec<(Retained<AVCaptureDevice>, Option<CameraSide>)> {
    let sides: Vec<_> = devices.iter().map(|device| side(device)).collect();
    offered::places(&sides)
        .into_iter()
        .filter_map(|place| Some((devices.get(place)?.clone(), *sides.get(place)?)))
        .collect()
}

/// The modes of `modes` a phone is opened in, by the rule of `offered`.
pub(super) fn offered_modes(modes: Vec<Mode>) -> Vec<Mode> {
    offered::modes(modes, |mode| (mode.mode.width, mode.mode.height), binned)
}

fn binned(mode: &Mode) -> bool {
    // SAFETY: a getter without arguments.
    #[allow(unsafe_code)]
    unsafe {
        mode.format.isVideoBinned()
    }
}

fn side(device: &AVCaptureDevice) -> Option<CameraSide> {
    // SAFETY: a getter without arguments.
    #[allow(unsafe_code)]
    let position = unsafe { device.position() };
    match position {
        AVCaptureDevicePosition::Front => Some(CameraSide::Front),
        AVCaptureDevicePosition::Back => Some(CameraSide::Back),
        _ => None,
    }
}

/// What a refusal the system remembers means.
pub(super) const fn refused(status: AVAuthorizationStatus) -> SourceError {
    reasons::of_permission(status.0)
}

/// What an error means, where it means more than its number.
pub(super) fn known(error: &NSError) -> Option<SourceError> {
    reasons::of_error(&error.domain().to_string(), error.code())
}

/// What a session has on a phone. It is made before the session runs and
/// goes after it.
pub(super) struct Attached {
    /// How the phone is held, as the camera of the session sees it.
    held: Retained<AVCaptureDeviceRotationCoordinator>,
    pictures: Retained<AVCaptureConnection>,
    /// When the pictures were turned last.
    turned: Option<Instant>,
    _observers: Observers,
}

impl Attached {
    /// Leaves the sound alone, has the pictures of `pictures` as they are
    /// taken, and tells `inbox` why the system ends `session`.
    pub(super) fn new(
        session: &AVCaptureSession,
        pictures: &AVCaptureVideoDataOutput,
        device: &AVCaptureDevice,
        inbox: &Arc<Inbox<CoreVideoBuffer>>,
    ) -> Result<Self, SourceError> {
        let medium = video()?;
        // SAFETY: live objects, before the session runs. The angle and the
        // mirror are of the connection from the camera to the output, which
        // is there once both are in the session. A connection takes a word
        // about its mirror only when it does not decide that itself, and
        // only where it can mirror at all. A coordinator needs no layer: it
        // is asked for the angle of capture alone.
        #[allow(unsafe_code)]
        let (held, connection) = unsafe {
            // The voice room has the audio session of the program, set for a
            // call. This one records no sound, and must not set it for that.
            session.setAutomaticallyConfiguresApplicationAudioSession(false);
            let connection = pictures
                .connectionWithMediaType(medium)
                .ok_or(SourceError::Unavailable("the camera is not connected"))?;
            // What is sent is what others would see. Only the user sees
            // themselves mirrored, and the window does that.
            connection.setAutomaticallyAdjustsVideoMirroring(false);
            if connection.isVideoMirroringSupported() {
                connection.setVideoMirrored(false);
            }
            let held = AVCaptureDeviceRotationCoordinator::initWithDevice_previewLayer(
                AVCaptureDeviceRotationCoordinator::alloc(),
                device,
                None,
            );
            (held, connection)
        };
        Ok(Self {
            held,
            pictures: connection,
            turned: None,
            _observers: autoreleasepool(|_| Observers::new(session, inbox)),
        })
    }

    /// Turns the pictures to how the phone is held, by the rule of
    /// `upright`: before the session runs, and again whenever the phone was
    /// turned. The system turns them itself, so they come here upright, and
    /// higher than wide while the phone is.
    ///
    /// The coordinator is asked, not observed: it tells its observers on the
    /// main thread, and a look four times a second is soon enough.
    pub(super) fn keep_upright(&mut self) {
        // SAFETY: getters, and an angle the connection says it takes: the
        // system ends the program over another.
        #[allow(unsafe_code)]
        unsafe {
            let wanted = self.held.videoRotationAngleForHorizonLevelCapture();
            let Some(angle) = upright::turn(self.pictures.videoRotationAngle(), wanted) else {
                return;
            };
            if self.pictures.isVideoRotationAngleSupported(angle) {
                self.pictures.setVideoRotationAngle(angle);
                self.turned = Some(Instant::now());
                tracing::info!(angle, "the picture of the camera was turned");
            }
        }
    }

    /// Whether the session may stand still because its pictures were just
    /// turned.
    pub(super) fn is_turning(&self) -> bool {
        upright::is_turning(self.turned.map(|turned| turned.elapsed()))
    }
}

/// Why `session` is over, if the notification of an interruption says so.
fn interrupted(notification: &NSNotification) -> Option<SourceError> {
    // SAFETY: a constant of the framework.
    #[allow(unsafe_code)]
    let key: &NSString = unsafe { AVCaptureSessionInterruptionReasonKey };
    let reason = notification.userInfo()?.objectForKey(key)?;
    let reason = reason.downcast::<NSNumber>().ok()?.integerValue();
    tracing::info!(reason, "the system interrupted the camera");
    reasons::of_interruption(reason)
}

/// Why the session is over, by the notification of an error it met.
fn failed(notification: &NSNotification) -> Option<SourceError> {
    // SAFETY: a constant of the framework.
    #[allow(unsafe_code)]
    let key: &NSString = unsafe { AVCaptureSessionErrorKey };
    let error = notification
        .userInfo()
        .and_then(|told| told.objectForKey(key))
        .and_then(|error| error.downcast::<NSError>().ok());
    let closed = SourceError::Closed(SourceKind::Camera);
    Some(error.map_or(closed, |error| failure("AVCaptureSession", &error)))
}

/// What listens to the notifications of a session, as long as this lives.
struct Observers(Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>);

impl Observers {
    fn new(session: &AVCaptureSession, inbox: &Arc<Inbox<CoreVideoBuffer>>) -> Self {
        // SAFETY: constants of the framework.
        #[allow(unsafe_code)]
        let (interruption, error) = unsafe {
            (
                AVCaptureSessionWasInterruptedNotification,
                AVCaptureSessionRuntimeErrorNotification,
            )
        };
        Self(vec![
            observe(interruption, session, inbox, interrupted),
            observe(error, session, inbox, failed),
        ])
    }
}

/// Ends `inbox` with what `read` makes of a notification of this name about
/// `session`. The source ends with it and stops the session, which would
/// otherwise run again by itself once the interruption is over.
fn observe(
    name: &NSString,
    session: &AVCaptureSession,
    inbox: &Arc<Inbox<CoreVideoBuffer>>,
    read: fn(&NSNotification) -> Option<SourceError>,
) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let inbox = Arc::clone(inbox);
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: the centre passes a notification that lives through the
        // call.
        #[allow(unsafe_code)]
        let notification = unsafe { notification.as_ref() };
        if let Some(why) = read(notification) {
            inbox.end(why);
        }
    });
    // SAFETY: the object is the one that posts these notifications. Without a
    // queue the block runs on the thread that posts, which may be any: it
    // holds the inbox alone, which is `Send` and `Sync`, and a function. The
    // centre keeps its own reference to it.
    #[allow(unsafe_code)]
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            Some(session),
            None,
            &block,
        )
    }
}

impl Drop for Observers {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let center = NSNotificationCenter::defaultCenter();
            for observer in &self.0 {
                // SAFETY: it is what the centre gave for the observer.
                #[allow(unsafe_code)]
                unsafe {
                    center.removeObserver(observer.as_ref());
                }
            }
        });
    }
}
