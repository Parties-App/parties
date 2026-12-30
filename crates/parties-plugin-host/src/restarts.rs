//! When a plugin that failed is started again.

use std::time::{Duration, Instant};

use crate::limits::{RESTART_DELAYS, RESTARTS_FORGOTTEN};

/// The failures of one plugin. The caller starts it anew, for it knows whether
/// the plugin is still wanted.
#[derive(Clone, Debug, Default)]
pub struct Restarts {
    failures: usize,
    last: Option<Instant>,
}

impl Restarts {
    /// The plugin failed at this moment. Answers how long to wait.
    pub fn failed(&mut self, now: Instant) -> Duration {
        let quiet = self.last.map(|last| now.saturating_duration_since(last));
        if quiet.is_some_and(|quiet| quiet >= RESTARTS_FORGOTTEN) {
            self.failures = 0;
        }
        self.last = Some(now);
        let delay = RESTART_DELAYS[self.failures.min(RESTART_DELAYS.len() - 1)];
        self.failures = self.failures.saturating_add(1);
        delay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn the_waits_grow_and_begin_anew_after_a_quiet_hour() {
        let mut now = Instant::now();
        let mut restarts = Restarts::default();
        let mut waits = |after: Duration| {
            now += after;
            restarts.failed(now).as_secs()
        };
        assert_eq!(waits(SECOND), 5);
        assert_eq!(waits(6 * SECOND), 30);
        assert_eq!(waits(31 * SECOND), 300);
        assert_eq!(waits(301 * SECOND), 300);
        assert_eq!(waits(3599 * SECOND), 300);
        assert_eq!(waits(3600 * SECOND), 5);
        assert_eq!(waits(6 * SECOND), 30);
    }
}
