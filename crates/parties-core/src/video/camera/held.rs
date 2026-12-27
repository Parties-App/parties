//! Which shares hold a camera, so that somebody else can wait for it: a share is
//! over at once for the session, and the camera of it is released later, on the
//! threads that captured it.

use parties_video::SourceRequest;
use tokio::sync::watch;

use super::super::{OpenedSource, ShareSource};
use super::end::RunningCamera;

/// How many shares hold a camera, or are about to open one.
pub(super) struct HeldCameras(watch::Sender<usize>);

impl HeldCameras {
    pub(super) fn new() -> Self {
        Self(watch::Sender::new(0))
    }

    pub(super) fn hold(&self) -> HeldCamera {
        self.0.send_modify(|held| *held += 1);
        HeldCamera(self.0.clone())
    }

    /// Returns once no share holds one.
    pub(super) async fn none(&self) {
        // The sender is `self`: it outlives the wait.
        let _ = self.0.subscribe().wait_for(|held| *held == 0).await;
    }
}

/// One of them, which is dropped after its camera.
pub(crate) struct HeldCamera(watch::Sender<usize>);

impl Drop for HeldCamera {
    fn drop(&mut self) {
        self.0.send_modify(|held| *held -= 1);
    }
}

/// What a share of a camera begins with. Its camera counts as held from here on
/// until [`HeldCamera`] is dropped, also while the share waits for the server.
pub(crate) struct CameraOfShare {
    /// The camera of its preview, still running.
    running: Option<RunningCamera>,
    held: HeldCamera,
}

impl CameraOfShare {
    pub(super) fn new(running: Option<RunningCamera>, held: HeldCamera) -> Self {
        Self { running, held }
    }

    /// The camera, if it is `source` and runs as `request` asks. One that runs
    /// otherwise is let go of.
    pub(crate) fn take(
        self,
        source: &ShareSource,
        request: &SourceRequest,
    ) -> (Option<OpenedSource>, HeldCamera) {
        let running = self
            .running
            .filter(|camera| camera.runs_as(source, request))
            .and_then(RunningCamera::take);
        (running, self.held)
    }
}

#[cfg(test)]
mod tests {
    use core::pin::pin;
    use core::time::Duration;

    use tokio::time::timeout;

    use super::super::{CameraPreviewState, CameraPreviews};
    use super::*;

    #[tokio::test]
    async fn the_cameras_are_released_when_the_last_who_holds_one_let_go() {
        let previews = CameraPreviews::new();
        previews.released().await;

        let source = ShareSource::Camera { id: "1".to_owned() };
        let first = previews.hand_over(&source).await;
        let second = previews.hand_over(&source).await;
        let mut released = pin!(previews.released());
        let still = timeout(Duration::ZERO, released.as_mut()).await;
        assert!(still.is_err(), "two shares wait for the server");
        drop(first);
        // The share has begun: it holds the camera on.
        let request = SourceRequest {
            fps: 30,
            max_size: None,
        };
        let (running, held) = second.take(&source, &request);
        assert!(running.is_none(), "there was no preview");
        let still = timeout(Duration::ZERO, released.as_mut()).await;
        assert!(still.is_err());
        drop(held);
        released.await;

        previews.state.send_replace(CameraPreviewState::Starting);
        let mut released = pin!(previews.released());
        let still = timeout(Duration::ZERO, released.as_mut()).await;
        assert!(still.is_err(), "a preview opens one");
        previews.state.send_replace(CameraPreviewState::Off);
        released.await;
    }
}
