//! How fast something may go on in the long run, and how much of it at once
//! after a quiet time.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

const NANOS_A_SECOND: u64 = 1_000_000_000;

/// Gives out the times at which the next may happen, in the order they are
/// asked for. Whoever got one waits until then: what is too much comes later,
/// and nothing is refused.
#[derive(Debug)]
pub(super) struct Pace {
    /// How many a second takes.
    a_second: u64,
    /// How far it may be behind, and then goes on without a pause.
    saved: Duration,
    /// When the next may happen; none before the first.
    next: Mutex<Option<Instant>>,
}

impl Pace {
    /// So many in a second. After a quiet time as many follow each other as
    /// `saved` has room for, and one more.
    pub const fn new(a_second: u64, saved: Duration) -> Self {
        Self {
            a_second,
            saved,
            next: Mutex::new(None),
        }
    }

    /// So many in a second, and so many at once after a quiet time.
    pub fn of_turns(a_second: u32, at_once: u32) -> Self {
        let between = Duration::from_secs(1) / a_second.max(1);
        Self::new(a_second.max(1).into(), between * at_once.saturating_sub(1))
    }

    /// The same, with nothing saved up yet.
    pub fn without_savings(self) -> Self {
        Self {
            next: Mutex::new(Some(Instant::now())),
            ..self
        }
    }

    /// Bytes: so many in a second, and so many at once.
    pub const fn of_bytes(a_second: u64, at_once: u64) -> Self {
        Self::new(a_second, Duration::from_millis(1000 * at_once / a_second))
    }

    /// Everything is saved up again: it is like a new one.
    pub fn is_rested(&self) -> bool {
        let next = *self.next.lock().unwrap_or_else(PoisonError::into_inner);
        let earliest = Instant::now().checked_sub(self.saved);
        next.is_none_or(|next| earliest.is_some_and(|earliest| next <= earliest))
    }

    /// When this many more may happen, all at once. Those behind them wait for
    /// as long as they take.
    pub fn turn(&self, many: usize) -> Instant {
        let now = Instant::now();
        let many = u64::try_from(many).unwrap_or(u64::MAX);
        let takes = Duration::from_nanos(many.saturating_mul(NANOS_A_SECOND) / self.a_second);
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        let at = match (*next, now.checked_sub(self.saved)) {
            (Some(next), Some(earliest)) => next.max(earliest),
            (Some(next), None) => next,
            // The clock itself began later than that.
            (None, earliest) => earliest.unwrap_or(now),
        };
        *next = Some(at + takes);
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many get their turn at once.
    fn at_once(pace: &Pace) -> usize {
        let now = Instant::now();
        (0..1000).take_while(|_| pace.turn(1) <= now).count()
    }

    #[tokio::test(start_paused = true)]
    async fn so_many_at_once_and_then_one_after_the_other() {
        // The clock of a test may have begun a moment ago.
        tokio::time::advance(Duration::from_secs(60)).await;
        let pace = Pace::of_turns(40, 80);
        assert!(pace.is_rested());
        assert_eq!(at_once(&pace), 80);
        // The one behind them, that was asked for as well, is the last.
        tokio::time::advance(Duration::from_millis(2020)).await;
        assert!(!pace.is_rested());
        tokio::time::advance(Duration::from_millis(10)).await;
        assert!(pace.is_rested());
        assert_eq!(at_once(&pace), 80);
        let quiet = Instant::now() + Duration::from_secs(60);
        tokio::time::advance(Duration::from_secs(60)).await;
        let pace = Pace::new(40, Duration::ZERO);
        let turns: Vec<_> = (0..3).map(|_| pace.turn(1) - quiet).collect();
        assert_eq!(turns, [0, 25, 50].map(Duration::from_millis));
    }

    #[tokio::test(start_paused = true)]
    async fn bytes_wait_for_those_before_them() {
        tokio::time::advance(Duration::from_secs(60)).await;
        let pace = Pace::of_bytes(1000, 2000);
        let now = Instant::now();
        assert!(pace.turn(1500) <= now);
        assert!(pace.turn(1500) <= now);
        // A thousand more than were saved.
        assert_eq!(pace.turn(1) - now, Duration::from_secs(1));
    }
}
