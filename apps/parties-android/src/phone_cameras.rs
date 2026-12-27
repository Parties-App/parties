//! The bridge to `Camera.java`, which has Android's Camera2: the cameras of
//! the phone as something to share.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use jni::errors::Error as JniError;
use jni::objects::{JByteBuffer, JIntArray, JObject};
use jni::{Env, JValue, jni_sig, jni_str};
use parties_core::video::{CameraTarget, OpenedSource, SourceError};
use parties_core::{Camera, ShareSource, ShareTargets, VideoSources};
use parties_encdec::{FrameError, GpuFrame, I420Frame};
use parties_video::clock::now_us;
use parties_video::{CapturedFrame, SourceKind, SourceRequest, VideoSource};

use crate::camera_list::{PhoneCamera, name, offered};
use crate::camera_picture::{Layout, Upright};
use crate::java::{Activity, JavaError, Object, text_lines, with_java};
use crate::java_numbers::{CameraAnswer, camera_answer};

/// The numbers of `Camera.shape`: the sizes, the distances, the display.
const SHAPE: usize = 6;

const NO_ANSWER: SourceError = SourceError::Unavailable("the phone's cameras do not answer");

/// The cameras of this phone.
pub struct PhoneCameras {
    activity: Activity,
    /// What was listed last: a page lists them before it opens one.
    listed: Mutex<Vec<PhoneCamera>>,
}

impl PhoneCameras {
    pub fn of(activity: Activity) -> Self {
        Self {
            activity,
            listed: Mutex::default(),
        }
    }

    /// Whether there is one.
    pub fn any(&self) -> bool {
        let started = Instant::now();
        let any = !self.list().is_empty();
        tracing::info!(took = ?started.elapsed(), any, "the phone was asked for its cameras");
        any
    }

    fn list(&self) -> Vec<PhoneCamera> {
        let told = with_java(|env| text_lines(env, self.activity.object(), jni_str!("cameras")));
        let cameras = match told {
            Ok(lines) => offered(&lines),
            Err(error) => {
                tracing::warn!(%error, "the cameras of the phone are not known");
                Vec::new()
            }
        };
        let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
        listed.clone_from(&cameras);
        cameras
    }

    fn find(&self, id: &str) -> Option<PhoneCamera> {
        let of = |cameras: &[PhoneCamera]| cameras.iter().find(|camera| camera.id == id).cloned();
        let known = of(&self.listed.lock().unwrap_or_else(PoisonError::into_inner));
        known.or_else(|| of(&self.list()))
    }
}

impl VideoSources for PhoneCameras {
    fn targets(&self) -> ShareTargets {
        let cameras = self.list().into_iter().map(|camera| CameraTarget {
            name: name(camera.side).to_owned(),
            id: camera.id,
            side: camera.side,
        });
        ShareTargets {
            cameras: cameras.collect(),
            ..ShareTargets::default()
        }
    }

    fn cameras(&self) -> Vec<Camera> {
        let camera = |camera: PhoneCamera| Camera {
            name: name(camera.side).to_owned(),
            source: ShareSource::Camera { id: camera.id },
            modes: camera.modes,
        };
        self.list().into_iter().map(camera).collect()
    }

    fn open(&self, source: &ShareSource) -> Result<OpenedSource, SourceError> {
        let ShareSource::Camera { id } = source else {
            return Err(SourceError::Unavailable("a phone shares its cameras alone"));
        };
        let camera = self
            .find(id)
            .ok_or(SourceError::Closed(SourceKind::Camera))?;
        Ok(OpenedSource {
            source: Box::new(CameraSource {
                java: JavaCamera::of(&self.activity).map_err(unreachable)?,
                camera,
                upright: Upright::default(),
                stopped: false,
            }),
            device: None,
            scaler: None,
            preview: None,
        })
    }
}

/// One run of a camera.
struct CameraSource {
    java: JavaCamera,
    camera: PhoneCamera,
    upright: Upright,
    stopped: bool,
}

impl VideoSource for CameraSource {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    /// It does not wait for the camera, nor for the user, who may be asked
    /// whether it may be used: until then there is no picture.
    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        let opening = self
            .camera
            .opening(request)
            .ok_or(SourceError::Unavailable("the camera lists no size"))?;
        tracing::info!(side = ?self.camera.side, ?opening, "a camera of the phone is opened");
        let numbers = [
            opening.width,
            opening.height,
            opening.slowest,
            opening.fastest,
        ];
        self.java
            .open(&self.camera.id, numbers.map(u32::cast_signed))
            .map_err(unreachable)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        let answer = self.java.next(timeout).map_err(unreachable)?;
        match camera_answer(answer) {
            CameraAnswer::Nothing => return Ok(None),
            CameraAnswer::Picture => {}
            CameraAnswer::Ended(error) => return Err(error),
        }
        let capture_us = now_us();
        let picture = self.java.read(|layout, planes, display| {
            let quarters = self.camera.upright_quarters(display);
            self.upright.picture(layout, planes, quarters)
        });
        let frame = picture.map_err(unreachable)?.map_err(|error| {
            tracing::warn!(%error, "a picture of the camera could not be read");
            SourceError::Unavailable("the camera gives pictures that cannot be read")
        })?;
        Ok(Some(CapturedFrame {
            frame: GpuFrame::from_i420(frame, capture_us),
            capture_us,
        }))
    }

    fn stop(&mut self) {
        if !std::mem::replace(&mut self.stopped, true) {
            self.java.close();
        }
    }
}

impl Drop for CameraSource {
    fn drop(&mut self) {
        self.stop();
    }
}

fn unreachable(error: JavaError) -> SourceError {
    tracing::warn!(%error, "a camera of the phone cannot be used");
    NO_ANSWER
}

/// A `Camera` of our Java.
struct JavaCamera(Object);

impl JavaCamera {
    fn of(activity: &Activity) -> Result<Self, JavaError> {
        activity
            .owned(
                jni_str!("camera"),
                jni_sig!("()Lapp/parties/client/Camera;"),
            )
            .map(Self)
    }

    /// `numbers`: the width, the height, the slowest rate and the fastest.
    fn open(&self, id: &str, numbers: [i32; 4]) -> Result<(), JavaError> {
        with_java(|env| {
            let id = env.new_string(id)?;
            let [width, height, slowest, fastest] = numbers.map(JValue::Int);
            env.call_method(
                &*self.0,
                jni_str!("open"),
                jni_sig!("(Ljava/lang/String;IIII)V"),
                &[JValue::Object(&id), width, height, slowest, fastest],
            )?
            .v()
        })
    }

    fn next(&self, timeout: Duration) -> Result<i32, JavaError> {
        let timeout = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        with_java(|env| {
            env.call_method(
                &*self.0,
                jni_str!("next"),
                jni_sig!("(I)I"),
                &[JValue::Int(timeout)],
            )?
            .i()
        })
    }

    /// Reads the picture [`next`](Self::next) told of, and lets go of it:
    /// `read` gets its layout, its planes, and how the display is turned.
    fn read(
        &self,
        read: impl FnOnce(&Layout, [&[u8]; 3], u8) -> Result<I420Frame, FrameError>,
    ) -> Result<Result<I420Frame, FrameError>, JavaError> {
        with_java(|env| {
            let shape = env
                .call_method(&*self.0, jni_str!("shape"), jni_sig!("()[I"), &[])?
                .l()?;
            let shape = env.cast_local::<JIntArray>(shape)?;
            let mut numbers = [0; SHAPE];
            shape.get_region(env, 0, &mut numbers)?;
            let [width, height, luma_row, chroma_row, chroma_step, display] =
                numbers.map(i32::unsigned_abs);
            let layout = Layout {
                width,
                height,
                luma_row: luma_row as usize,
                chroma_row: chroma_row as usize,
                chroma_step: chroma_step as usize,
            };
            let planes = [
                self.plane(env, 0)?,
                self.plane(env, 1)?,
                self.plane(env, 2)?,
            ];
            let bytes = [
                memory_of(env, &planes[0])?,
                memory_of(env, &planes[1])?,
                memory_of(env, &planes[2])?,
            ];
            let picture = read(&layout, bytes, (display % 4) as u8);
            env.call_method(&*self.0, jni_str!("done"), jni_sig!("()V"), &[])?
                .v()?;
            Ok(picture)
        })
    }

    fn plane<'local>(
        &self,
        env: &mut Env<'local>,
        index: i32,
    ) -> Result<JByteBuffer<'local>, JniError> {
        let plane: JObject<'local> = env
            .call_method(
                &*self.0,
                jni_str!("plane"),
                jni_sig!("(I)Ljava/nio/ByteBuffer;"),
                &[JValue::Int(index)],
            )?
            .l()?;
        env.cast_local::<JByteBuffer>(plane)
    }

    fn close(&self) {
        let closed = with_java(|env| {
            env.call_method(&*self.0, jni_str!("close"), jni_sig!("()V"), &[])?
                .v()
        });
        if let Err(error) = closed {
            tracing::error!(%error, "a camera of the phone may still be open");
        }
    }
}

/// The memory of a plane of the picture that is being read.
#[expect(unsafe_code, reason = "the planes are memory of the camera")]
fn memory_of<'plane>(
    env: &Env<'_>,
    plane: &'plane JByteBuffer<'_>,
) -> Result<&'plane [u8], JniError> {
    let (start, length) = (
        env.get_direct_buffer_address(plane)?,
        env.get_direct_buffer_capacity(plane)?,
    );
    // SAFETY: a direct buffer of Java over a plane of an `Image`: `length`
    // bytes from `start`, which is not null. The memory stays until the image
    // is closed. Only `Camera.done` and `Camera.close` close the one that is
    // read, which this library calls: `JavaCamera::read` after its last use of
    // the slice, and `CameraSource::stop`, which has the source for itself.
    // The camera does not write to an image that was handed out.
    Ok(unsafe { std::slice::from_raw_parts(start, length) })
}
