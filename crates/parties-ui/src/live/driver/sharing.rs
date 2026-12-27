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
        let id = Self::session_id(engine, session)?;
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
