//! What a caller asks about cameras: the list, the preview outside a share,
//! and another camera for the share that runs.

use super::camera::{Camera, CameraFormat, CameraPreviewState};
use super::{ShareSource, SourceError, VideoControl, VideoError, VideoFrames};
use crate::engine::SessionId;
use crate::session::video::VideoCommand;

impl VideoControl {
    /// The cameras, each with the modes it offers: what a settings page
    /// lists outside a room ([`Camera`]). No screen and no window is
    /// listed for it. The list is read on the blocking pool; a client
    /// without a video host lists the test pattern that stands for a
    /// camera.
    pub async fn cameras(&self) -> Vec<Camera> {
        let host = self.engine.video.host();
        self.engine
            .runtime
            .spawn_blocking(move || host.sources.cameras())
            .await
            .unwrap_or_default()
    }

    /// Starts the preview of a camera outside a room, in place of the one
    /// that runs: the camera is opened on a thread of its own, and its
    /// pictures are read from [`VideoControl::camera_preview_frames`]. No
    /// encoder runs and nothing is sent. Where it stands is
    /// [`VideoControl::camera_preview`]: a camera that does not open is
    /// [`CameraPreviewState::Failed`] there, not an error here.
    ///
    /// The preview ends with [`VideoControl::stop_camera_preview`], and by
    /// itself when a camera is shared into a room
    /// ([`VideoControl::share`]).
    ///
    /// # Errors
    ///
    /// [`SourceError::Unavailable`] for a source that is no camera, and
    /// when no thread can be started; [`SourceError::InUse`] while a camera
    /// goes from its preview into a room. Nothing is opened then.
    pub fn start_camera_preview(
        &self,
        camera: &Camera,
        format: CameraFormat,
    ) -> Result<(), SourceError> {
        self.engine
            .video
            .cameras
            .start(self.engine.video.host(), camera, format)
    }

    /// Ends the camera preview. The camera is released on the preview's
    /// thread, within [`CAMERA_PREVIEW_POLL`] and what the camera takes to
    /// stop; [`CameraPreviewState::Off`] is said after that. Nothing
    /// happens without a preview.
    pub fn stop_camera_preview(&self) {
        self.engine.video.cameras.stop();
    }

    /// Where the camera preview stands, and a way to wait for it to
    /// change.
    #[must_use]
    pub fn camera_preview(&self) -> tokio::sync::watch::Receiver<CameraPreviewState> {
        self.engine.video.cameras.subscribe()
    }

    /// Returns once the engine holds no camera: the preview and every share of
    /// one have ended, and their threads have let go of it. Whoever needs the
    /// camera for something else waits for this, and bounds the wait: it ends
    /// nothing by itself, and a driver may take its time.
    pub async fn cameras_released(&self) {
        self.engine.video.cameras.released().await;
    }

    /// Where the pictures of the camera preview are read, as they were
    /// captured. `None` without a preview. The slot is there as soon as
    /// the preview was started, and has pictures once the camera runs and
    /// somebody reads it ([`PreviewSlot`]). Never waits.
    #[must_use]
    pub fn camera_preview_frames(&self) -> Option<VideoFrames> {
        self.engine.video.cameras.frames()
    }

    /// Goes over to another camera while one is shared: from the one at
    /// the front of a phone to the one at its back. The share, its track
    /// and its viewers stay; the pictures of the new camera begin with a
    /// keyframe, and until the first of them the viewers keep the last one
    /// they have. [`Share::source`](super::Share::source) names the camera
    /// once it runs, and this returns then.
    ///
    /// The camera before is let go of first, as a phone does not run two.
    /// When the new one does not open, or gives no picture within
    /// [`CAMERA_TURN_WAIT`](super::turning::CAMERA_TURN_WAIT), the share
    /// goes back to it.
    ///
    /// # Errors
    ///
    /// [`VideoError::NotSharing`] while no camera is live,
    /// [`VideoError::Busy`] while it turns already, and
    /// [`VideoError::Source`] for the camera that did not open.
    pub async fn turn_camera(
        &self,
        session: SessionId,
        source: ShareSource,
    ) -> Result<(), VideoError> {
        self.ask(session, |reply| VideoCommand::Turn { source, reply })
            .await
    }
}
