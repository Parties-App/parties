//! What the user shares into the room of their voice.

use parties_core::{Engine, ShareKind as VideoKind, ShareSettings, ShareSource, VideoError};

use super::super::effect::Outcome;
use super::super::source::SessionKey;
use super::Shared;
use crate::msg;

impl Shared {
    /// Returns once the source is open, which may take seconds, or with the
    /// reason nothing is shared.
    pub(super) async fn share(
        engine: &Engine,
        session: SessionKey,
        source: ShareSource,
        settings: ShareSettings,
    ) -> Option<Outcome> {
        let failed = match source.kind() {
            VideoKind::Screen => msg::failed_share_screen(),
            VideoKind::Camera => msg::failed_turn_on_camera(),
        };
        let Some(id) = Self::session_id(engine, session) else {
            // Nobody takes over the camera the user saw themselves with.
            if source.kind() == VideoKind::Camera {
                engine.video().stop_camera_preview();
            }
            return None;
        };
        let shared = engine.video().share(id, source, settings).await;
        refused(failed, shared)
    }

    /// Returns with the first picture of the other camera, or with the reason
    /// there is none.
    pub(super) async fn turn_camera(
        engine: &Engine,
        session: SessionKey,
        source: ShareSource,
    ) -> Outcome {
        let result = match Self::session_id(engine, session) {
            Some(id) => engine.video().turn_camera(id, source.clone()).await,
            None => Err(VideoError::NoSuchSession),
        };
        Outcome::CameraTurned { source, result }
    }

    pub(super) async fn stop_share(
        engine: &Engine,
        session: SessionKey,
        kind: VideoKind,
    ) -> Option<Outcome> {
        let failed = match kind {
            VideoKind::Screen => msg::failed_stop_screen(),
            VideoKind::Camera => msg::failed_turn_off_camera(),
        };
        let id = Self::session_id(engine, session)?;
        refused(failed, engine.video().stop_share(id, kind).await)
    }
}

fn refused(failed: &str, result: Result<(), VideoError>) -> Option<Outcome> {
    result.err().map(|error| Outcome::VideoRefused {
        failed: failed.to_owned(),
        error,
    })
}

#[cfg(test)]
mod tests {
    use core::time::Duration;
    use std::sync::Arc;

    use parties_core::video::SyntheticSources;
    use parties_core::{
        Camera, CameraFormat, CameraPreviewState, HeadlessPlatform, VideoHost, VideoSources,
    };
    use parties_store::Store;
    use parties_transport::handshake::client::ClientInfo;

    use super::*;

    #[tokio::test]
    async fn the_camera_of_a_share_for_a_session_that_is_gone_goes_off() {
        let about = ClientInfo {
            name: "parties-ui tests".to_owned(),
            version: "0".to_owned(),
            platform: "test".to_owned(),
        };
        let platform = HeadlessPlatform::in_memory(about).with_video(VideoHost::synthetic());
        let store = Store::open_in_memory().expect("a database in memory");
        let engine = Engine::new(Arc::new(platform), store).expect("inside a runtime");
        let video = engine.video();
        let patterns = SyntheticSources.targets().synthetic.into_iter();
        let pattern = (patterns.map(|target| target.pattern))
            .find(|pattern| pattern.kind == VideoKind::Camera);
        let camera = Camera {
            name: "Front camera".to_owned(),
            source: ShareSource::Synthetic(pattern.expect("the pattern of a camera")),
            modes: Vec::new(),
        };
        let format = CameraFormat {
            max_height: Some(720),
            fps: 30,
        };
        video
            .start_camera_preview(&camera, format)
            .expect("it starts");
        let mut state = video.camera_preview();
        let mut is = async |wanted: CameraPreviewState| {
            let is = state.wait_for(|state| *state == wanted);
            let is = tokio::time::timeout(Duration::from_secs(10), is).await;
            assert!(matches!(is, Ok(Ok(_))), "{wanted:?}");
        };
        is(CameraPreviewState::Running).await;

        let settings = ShareSettings::camera();
        let shared = Shared::share(&engine, SessionKey(7), camera.source, settings).await;
        assert!(shared.is_none());
        is(CameraPreviewState::Off).await;
    }
}
