//! How often a plugin writes (docs/architecture/21-plugins.md, section 4.3).
//! It takes the time as an argument.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use crate::limits::{MAX_POSTS, POSTS_IN};

/// When a plugin posted or deleted something, as far as it still counts. It
/// outlives a run, or a plugin that is started again could begin anew.
#[derive(Debug, Default)]
pub struct Posts(Mutex<VecDeque<Instant>>);

impl Posts {
    /// Counts one more, if there may be one.
    pub(crate) fn take(&self, now: Instant) -> bool {
        let mut counted = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let is_old = |at: &Instant| now.saturating_duration_since(*at) >= POSTS_IN;
        while counted.front().is_some_and(is_old) {
            counted.pop_front();
        }
        if counted.len() >= MAX_POSTS {
            return false;
        }
        counted.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn there_are_ten_in_any_ten_seconds() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let posts = Posts::default();
        let taken: Vec<_> = (0..12_000)
            .step_by(100)
            .filter(|ms| posts.take(at(*ms)))
            .collect();
        let first = (0..1000).step_by(100);
        let then = (10_000..11_000).step_by(100);
        assert_eq!(taken, first.chain(then).collect::<Vec<_>>());
    }
}
