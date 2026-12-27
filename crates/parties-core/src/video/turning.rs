//! A camera that can be exchanged for another while it is shared: the
//! source between the send pipeline and the cameras of the host.
//!
//! The session asks for another camera ([`Turn::ask`]) and hears when it
//! runs, or that it does not ([`Turn::turned`]). Everything else happens on
//! the capture thread of the pipeline, in [`VideoSource::next_frame`]: the
//! camera that runs is stopped, the other is opened and asked for the same
//! size and rate, and its first picture ends the turn and is a keyframe
//! ([`FrameDetail::new_scene`]). Nothing waits
//! meanwhile, so that a share is stopped as quickly as ever. A camera that
//! fails before its first picture is given up for the one before it, and the
//! turn has ended when that one was opened again; when it does not open
//! either, the share ends with its error.

use core::time::Duration;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_video::{
    CapturedFrame, FrameDetail, SourceError, SourceKind, SourceRequest, VideoSource,
};
use tokio::sync::Notify;
use tokio::time::Instant;

use super::camera::HeldCamera;
use super::{ShareSource, VideoHost};
use crate::session::video::VideoReply;

/// How long the first picture of another camera is waited for before the
/// share goes back to the one it had.
pub const CAMERA_TURN_WAIT: Duration = Duration::from_secs(4);

/// The camera asked for, and who waits for it.
struct Asked {
    source: ShareSource,
    reply: VideoReply,
}

/// How a turn ended.
pub(crate) struct Turned {
    /// The camera that was asked for.
    pub(crate) source: ShareSource,
    pub(crate) result: Result<(), SourceError>,
    pub(crate) reply: VideoReply,
}

enum State {
    Still,
    Asked(Asked),
    /// The capture thread has it.
    Turning,
    Turned(Turned),
}

/// What the session and the capture thread share of the turns of a camera:
/// one at a time.
pub(crate) struct Turn {
    state: Mutex<State>,
    wake: Arc<Notify>,
}

impl Turn {
    /// `wake` is told when a turn has ended.
    pub(crate) fn new(wake: Arc<Notify>) -> Self {
        Self {
            state: Mutex::new(State::Still),
            wake,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Plain data: a panic while the lock was held left it whole.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for another camera. Gives `reply` back while a turn is under
    /// way.
    pub(crate) fn ask(&self, source: ShareSource, reply: VideoReply) -> Result<(), VideoReply> {
        let mut state = self.lock();
        if !matches!(*state, State::Still) {
            return Err(reply);
        }
        *state = State::Asked(Asked { source, reply });
        Ok(())
    }

    /// How the turn ended, once.
    pub(crate) fn turned(&self) -> Option<Turned> {
        let mut state = self.lock();
        if !matches!(*state, State::Turned(_)) {
            return None;
        }
        match core::mem::replace(&mut *state, State::Still) {
            State::Turned(turned) => Some(turned),
            _ => None,
        }
    }

    fn take_asked(&self) -> Option<Asked> {
        let mut state = self.lock();
        if !matches!(*state, State::Asked(_)) {
            return None;
        }
        match core::mem::replace(&mut *state, State::Turning) {
            State::Asked(asked) => Some(asked),
            _ => None,
        }
    }

    fn say(&self, turned: Turned) {
        *self.lock() = State::Turned(turned);
        self.wake.notify_one();
    }
}

/// A turn whose camera has not given a picture yet.
struct UnderWay {
    /// What the share had before.
    before: ShareSource,
    reply: VideoReply,
    until: Instant,
}

/// The source of a shared camera. See the module documentation.
pub(crate) struct TurningCamera {
    host: Arc<VideoHost>,
    source: ShareSource,
    /// `None` while there is none: the other did not open.
    camera: Option<Box<dyn VideoSource>>,
    /// What the camera was asked for: `None` before it was started.
    request: Option<SourceRequest>,
    turn: Arc<Turn>,
    under_way: Option<UnderWay>,
    /// Another camera was put in place, and gave no picture yet.
    replaced: bool,
    /// The last picture was the first of another camera.
    new_scene: bool,
    /// Last: it says that the camera is released.
    _held: Option<HeldCamera>,
}

impl TurningCamera {
    /// `running`: what `camera` was asked for already, when it runs.
    pub(crate) fn new(
        host: Arc<VideoHost>,
        source: ShareSource,
        (camera, held): (Box<dyn VideoSource>, Option<HeldCamera>),
        running: Option<SourceRequest>,
        turn: Arc<Turn>,
    ) -> Self {
        Self {
            host,
            source,
            camera: Some(camera),
            request: running,
            turn,
            under_way: None,
            replaced: false,
            new_scene: false,
            _held: held,
        }
    }

    /// Lets go of the camera and opens `source` in its place.
    fn replace(&mut self, source: &ShareSource) -> Result<(), SourceError> {
        self.stop();
        self.replaced = true;
        self.source = source.clone();
        let opened = self.host.sources.open(source)?;
        if opened.device.is_some() {
            return Err(SourceError::Unavailable(
                "a camera on a graphics device of its own is not turned to",
            ));
        }
        let camera = self.camera.insert(opened.source);
        match &self.request {
            Some(request) => camera.start(request),
            None => Ok(()),
        }
    }

    fn begin(&mut self, asked: Asked) -> Result<(), SourceError> {
        if asked.source == self.source {
            self.turn.say(Turned {
                source: asked.source,
                result: Ok(()),
                reply: asked.reply,
            });
            return Ok(());
        }
        let before = self.source.clone();
        let replaced = self.replace(&asked.source);
        self.under_way = Some(UnderWay {
            before,
            reply: asked.reply,
            until: Instant::now() + CAMERA_TURN_WAIT,
        });
        match replaced {
            Ok(()) => Ok(()),
            Err(error) => self.go_back(error),
        }
    }

    /// The camera that was turned to gave a picture.
    fn arrived(&mut self) {
        if let Some(under_way) = self.under_way.take() {
            self.turn.say(Turned {
                source: self.source.clone(),
                result: Ok(()),
                reply: under_way.reply,
            });
        }
    }

    /// The camera failed: while it is turned to the one before comes back,
    /// else the share is over.
    fn go_back(&mut self, error: SourceError) -> Result<(), SourceError> {
        let Some(under_way) = self.under_way.take() else {
            return Err(error);
        };
        tracing::warn!(%error, "the camera turned to does not run: back to the one before");
        let source = self.source.clone();
        let back = self.replace(&under_way.before);
        // Said once it is settled what the share goes on with, or that it
        // does not.
        self.turn.say(Turned {
            source,
            result: Err(error),
            reply: under_way.reply,
        });
        back
    }
}

impl VideoSource for TurningCamera {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        if self.request.as_ref() == Some(request) {
            // The camera of the preview: it runs already.
            return Ok(());
        }
        self.request = Some(*request);
        match &mut self.camera {
            Some(camera) => camera.start(request),
            None => Err(SourceError::Closed(SourceKind::Camera)),
        }
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        if self.under_way.is_none()
            && let Some(asked) = self.turn.take_asked()
        {
            self.begin(asked)?;
        }
        let Some(camera) = &mut self.camera else {
            return Err(SourceError::Closed(SourceKind::Camera));
        };
        match camera.next_frame(timeout) {
            Ok(Some(frame)) => {
                self.arrived();
                self.new_scene = core::mem::take(&mut self.replaced);
                Ok(Some(frame))
            }
            Ok(None) => {
                let late = self
                    .under_way
                    .as_ref()
                    .is_some_and(|under_way| Instant::now() >= under_way.until);
                if late {
                    self.go_back(SourceError::Unavailable("the camera gives no picture"))?;
                }
                Ok(None)
            }
            Err(error) => self.go_back(error).map(|()| None),
        }
    }

    fn set_rate(&mut self, fps: u32) {
        if let Some(request) = &mut self.request {
            request.fps = fps;
        }
        if let Some(camera) = &mut self.camera {
            camera.set_rate(fps);
        }
    }

    fn last_frame_used(&mut self, used: bool) {
        if let Some(camera) = &mut self.camera {
            camera.last_frame_used(used);
        }
    }

    fn last_frame_detail(&self) -> FrameDetail {
        let camera = self.camera.as_ref();
        FrameDetail {
            new_scene: self.new_scene,
            ..camera
                .map(|camera| camera.last_frame_detail())
                .unwrap_or_default()
        }
    }

    fn stop(&mut self) {
        if let Some(mut camera) = self.camera.take() {
            camera.stop();
        }
    }
}
