//! How often something may be done, and how often at once after a quiet time.

use core::time::Duration;

use parties_proto::limits::RateLimit;
use tokio::time::Instant;

/// So many a second, and so many at once.
#[derive(Debug)]
pub(crate) struct Pace {
    between: Duration,
    /// What is saved up in a quiet time.
    saved: Duration,
    /// When everything was used up; none before the first.
    used: Option<Instant>,
}

impl Pace {
    pub fn new(a_second: u32, at_once: u32) -> Self {
        Self::of(RateLimit::per_second(a_second, at_once))
    }

    pub fn of(limit: RateLimit) -> Self {
        let (between, at_once) = (limit.interval(), limit.burst);
        Self {
            between,
            saved: between * at_once.saturating_sub(1),
            used: None,
        }
    }

    /// When the next may be: a moment that has passed for now.
    pub fn next_at(&self, now: Instant) -> Instant {
        let used = self.used.unwrap_or(now);
        used.checked_sub(self.saved).map_or(now, |at| at.max(now))
    }

    /// Takes one.
    ///
    /// # Errors
    ///
    /// When the next may be: it is too early.
    pub fn take(&mut self, now: Instant) -> Result<(), Instant> {
        let at = self.next_at(now);
        if at > now {
            return Err(at);
        }
        let used = self.used.unwrap_or(now).max(now);
        self.used = Some(used + self.between);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_once(pace: &mut Pace) -> usize {
        let now = Instant::now();
        (0..1000).take_while(|_| pace.take(now).is_ok()).count()
    }

    #[tokio::test(start_paused = true)]
    async fn so_many_at_once_and_then_one_after_the_other() {
        let mut pace = Pace::new(40, 80);
        assert_eq!(at_once(&mut pace), 80);
        let now = Instant::now();
        let next = pace.take(now).expect_err("it is too early");
        assert_eq!(next - now, Duration::from_millis(25));
        tokio::time::advance(Duration::from_millis(24)).await;
        assert_eq!(at_once(&mut pace), 0);
        tokio::time::advance(Duration::from_millis(1)).await;
        assert_eq!(at_once(&mut pace), 1);
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(at_once(&mut pace), 40);
        // Nothing is saved up beyond what there is at once.
        tokio::time::advance(Duration::from_secs(3600)).await;
        assert_eq!(at_once(&mut pace), 80);
    }
}
