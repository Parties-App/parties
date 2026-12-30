//! Something that is given evenly and may be saved up, up to a point.

use std::time::{Duration, Instant};

/// It is counted in whatever unit the owner likes.
#[derive(Clone, Debug)]
pub(crate) struct Bucket {
    a_second: f64,
    most: f64,
    saved: f64,
    at: Instant,
}

impl Bucket {
    /// A full one.
    pub(crate) fn new(a_second: f64, most: f64, now: Instant) -> Self {
        Self {
            a_second,
            most,
            saved: most,
            at: now,
        }
    }

    /// What is there now. Below zero when more was taken than there was.
    pub(crate) fn saved(&mut self, now: Instant) -> f64 {
        let passed = now.saturating_duration_since(self.at);
        self.at = self.at.max(now);
        self.saved = (self.saved + passed.as_secs_f64() * self.a_second).min(self.most);
        self.saved
    }

    /// Takes this much, whether it is there or not.
    pub(crate) fn take(&mut self, amount: f64) {
        self.saved = (self.saved - amount).min(self.most);
    }

    /// Forgets what is owed beyond this.
    pub(crate) fn owe_at_most(&mut self, amount: f64) {
        self.saved = self.saved.max(-amount);
    }

    /// How long it takes until this much is there.
    pub(crate) fn until(&self, amount: f64) -> Duration {
        let missing = (amount.min(self.most) - self.saved).max(0.0);
        Duration::try_from_secs_f64(missing / self.a_second).unwrap_or(Duration::MAX)
    }

    /// What it is given in a second.
    pub(crate) fn a_second(&self) -> f64 {
        self.a_second
    }
}
