//! How long the task of a wait was not polled. That is all it says: the
//! program under test runs on the same runtime, and one that keeps the workers
//! busy looks the same here as a process that did not run.

use core::fmt;
use core::time::Duration;

use tokio::time::Instant;

use super::ENDS_WITHIN;

/// How often a wait looks at the time.
pub const LOOK: Duration = Duration::from_millis(5);

/// The looks of a wait that ends within [`ENDS_WITHIN`].
pub struct Looks {
    began: Instant,
    last: Instant,
    longest_pause: Duration,
}

impl Looks {
    pub const fn begin(now: Instant) -> Self {
        Self {
            began: now,
            last: now,
            longest_pause: Duration::ZERO,
        }
    }

    /// Looks at the time. Returns whether some is left.
    pub fn look(&mut self, now: Instant) -> bool {
        self.longest_pause = self.longest_pause.max(now - self.last);
        self.last = now;
        now - self.began < ENDS_WITHIN
    }
}

/// For the message of a wait that has ended in nothing.
impl fmt::Display for Looks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let waited = (self.last - self.began).as_millis();
        let pause = self.longest_pause.as_millis();
        write!(
            f,
            "in {waited} ms (the task of this wait was not polled for up to {pause} ms)"
        )
    }
}

#[test]
fn a_wait_ends_by_the_clock_and_knows_its_longest_pause() {
    let start = Instant::now();
    let mut looks = Looks::begin(start);
    let pause = ENDS_WITHIN / 2;
    assert!(looks.look(start + LOOK));
    assert!(looks.look(start + LOOK + pause));
    assert!(looks.look(start + LOOK * 2 + pause));
    assert_eq!(looks.longest_pause, pause);
    assert!(!looks.look(start + ENDS_WITHIN));
    assert_eq!(looks.longest_pause, pause, "not the last one");
}
