//! How many of the sounds a page asks for a client takes.

use std::time::Duration;

use crate::limits::{PAGE_SOUNDS_A_SECOND, UNSEEN_SOUND_EVERY};

/// What a client takes of the sounds of one page: four at once and four a
/// second, and one in ten seconds while nobody sees the page. One more is not
/// taken and counts for nothing, so a page asks again as often as it likes.
///
/// It goes by no clock of its own: the moments it is told count from one that
/// stays the same.
#[derive(Clone, Debug, Default)]
pub struct Cues {
    /// When as many can be taken at once as ever.
    rested_at: Duration,
    /// When the last one was taken of a page nobody saw.
    unseen_at: Option<Duration>,
}

impl Cues {
    /// Counts one that is asked for at `now`, if it is taken.
    pub fn takes(&mut self, now: Duration, is_seen: bool) -> bool {
        const EACH: Duration = Duration::from_millis(1_000 / PAGE_SOUNDS_A_SECOND as u64);
        const OTHERS: Duration = EACH.saturating_mul(PAGE_SOUNDS_A_SECOND as u32 - 1);
        let rested_at = self.rested_at.max(now);
        let is_soon = |last: Duration| now.saturating_sub(last) < UNSEEN_SOUND_EVERY;
        if rested_at - now > OTHERS || (!is_seen && self.unseen_at.is_some_and(is_soon)) {
            return false;
        }
        self.rested_at = rested_at + EACH;
        if !is_seen {
            self.unseen_at = Some(now);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many of a hundred are taken at this moment.
    fn count(cues: &mut Cues, ms: u64, is_seen: bool) -> usize {
        let now = Duration::from_millis(ms);
        (0..100).filter(|_| cues.takes(now, is_seen)).count()
    }

    #[test]
    fn four_are_taken_at_once_and_four_a_second() {
        let mut cues = Cues::default();
        for (ms, taken) in [(0, 4), (249, 0), (250, 1), (1_000, 3), (60_000, 4)] {
            assert_eq!(count(&mut cues, ms, true), taken, "{ms}");
        }
    }

    #[test]
    fn of_a_page_nobody_sees_one_is_taken_in_ten_seconds() {
        let mut cues = Cues::default();
        // What was heard while somebody looked does not count for it.
        assert_eq!(count(&mut cues, 0, true), 4);
        assert_eq!(count(&mut cues, 250, false), 1);
        assert_eq!(count(&mut cues, 9_000, false), 0);
        // One that was not taken takes the place of no other.
        assert_eq!(count(&mut cues, 9_000, true), 4);
        assert_eq!(count(&mut cues, 10_249, false), 0);
        assert_eq!(count(&mut cues, 10_250, false), 1);
    }
}
