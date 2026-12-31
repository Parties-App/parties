//! What a plugin did lately, where its host counts that over all its runs
//! (docs/architecture/21-plugins.md, section 4.3). It takes the time as an
//! argument.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::limits::{MAX_POSTS, MAX_STARTS, POSTS_IN, STARTS_IN};

/// When a plugin wrote into the chat and when it began an activity, as far as
/// that still counts. It outlives a run, or a plugin that is started again
/// could begin anew.
#[derive(Debug, Default)]
pub struct Deeds {
    posts: Counted,
    starts: Counted,
}

impl Deeds {
    /// Counts one more message that is posted or deleted, if there may be one.
    pub(crate) fn post(&self, now: Instant) -> bool {
        self.posts.take(now, MAX_POSTS, POSTS_IN)
    }

    /// Counts one more activity, if the plugin may start one.
    pub(crate) fn start(&self, now: Instant) -> bool {
        self.starts.take(now, MAX_STARTS, STARTS_IN)
    }
}

#[derive(Debug, Default)]
struct Counted(Mutex<VecDeque<Instant>>);

impl Counted {
    fn take(&self, now: Instant, most: usize, within: Duration) -> bool {
        let mut counted = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let is_old = |at: &Instant| now.saturating_duration_since(*at) >= within;
        while counted.front().is_some_and(is_old) {
            counted.pop_front();
        }
        if counted.len() >= most {
            return false;
        }
        counted.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_ten_of_each_in_any_ten_seconds() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let deeds = Deeds::default();
        let first = (0..1000).step_by(100);
        let then = (10_000..11_000).step_by(100);
        let expected: Vec<u64> = first.chain(then).collect();
        let kinds: [fn(&Deeds, Instant) -> bool; 2] = [Deeds::post, Deeds::start];
        for take in kinds {
            let tried = (0..12_000).step_by(100);
            let taken: Vec<_> = tried.filter(|ms| take(&deeds, at(*ms))).collect();
            assert_eq!(taken, expected);
        }
    }
}
