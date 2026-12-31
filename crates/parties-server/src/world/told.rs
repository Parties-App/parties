//! What a session is told only when its client names the feature it belongs to,
//! and the server has it.

use parties_proto::v2;
use parties_proto::version::{FEATURE_PLUGINS, FEATURE_REPORTS};

use super::World;

/// What a session was told of such things.
#[derive(Debug)]
pub(super) struct Told {
    /// The number of open reports; `None` for a client that is never told.
    pub reports: Option<u32>,
    /// It hears which plugins run, and of their activities.
    pub plugins: bool,
}

impl World {
    /// The snapshot as a session gets it that signs in with these features,
    /// and what it was told with that. The cache key goes to such a session,
    /// here and nowhere else: a refusal, the server query and
    /// [`World::snapshot`] do not carry it.
    pub(super) fn ready_at_sign_in(
        &self,
        ready: v2::Ready,
        features: &[String],
    ) -> (v2::Ready, Told) {
        let names = |name: &str| features.iter().any(|feature| feature == name);
        let told = Told {
            reports: names(FEATURE_REPORTS).then_some(ready.open_reports),
            // Without plugins the database may still hold activities of before.
            plugins: names(FEATURE_PLUGINS) && self.plugins.is_some(),
        };
        let ready = v2::Ready {
            picture_cache_key: self.cache_key.expose().to_vec().into(),
            open_reports: told.reports.unwrap_or(0),
            ..ready
        };
        let ready = if told.plugins {
            ready
        } else {
            v2::Ready {
                plugins: Vec::new(),
                activities: Vec::new(),
                party_time_ms: 0,
                ..ready
            }
        };
        (ready, told)
    }
}
