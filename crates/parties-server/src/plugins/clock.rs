//! The time of the party (`docs/architecture/21-plugins.md` section 6).

use std::time::Instant;

use parties_perm::Timestamp;

/// The clock of the party: the time of day when the server started, and from
/// then on steady. A clock of the computer that is set right moves nothing.
#[derive(Clone, Copy, Debug)]
pub struct PartyClock {
    at_start: Timestamp,
    start: Instant,
}

impl PartyClock {
    /// One that shows this time of day now.
    #[must_use]
    pub fn start(at: Timestamp) -> Self {
        Self {
            at_start: at,
            start: Instant::now(),
        }
    }

    pub(crate) fn now_ms(&self) -> u64 {
        let passed = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.at_start.0.saturating_add(passed)
    }
}
