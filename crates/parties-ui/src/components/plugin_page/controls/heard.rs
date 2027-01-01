//! What a page says a field or a slider has in it, against what the person did
//! with it meanwhile.
//!
//! A page is made while the person goes on. So what it says can be the answer to
//! a letter that is three letters old, and it does not say to which. The rule is
//! the one of `docs/architecture/21-plugins.md` section 5.7:
//!
//! - What the page said before, it does not say again: nothing happens.
//! - What the person put there a short while ago, and the page did not say since,
//!   is an echo. It stands there already, or something newer does, and that stays.
//! - Anything else is the page's own word, and counts.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The most of what a person did that waits for an echo. The plugin hears the
/// last of what waits for it, so few of these are ever answered.
const MAX_TOLD: usize = 256;

/// What a page says of a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    /// What it said before. What that was to do is done, or is still to be.
    Same,
    /// An echo of something that is not there any more. What is there stays, and
    /// what the page said before is over.
    Late,
    /// This is to be there.
    Counts,
}

/// The state of one control. What was in it is known by a number for each value
/// and not kept: it can be long, and it can be nobody's business.
#[derive(Debug)]
pub(super) struct Heard {
    /// What the page said last.
    asked: u64,
    /// That was its own word and no echo.
    is_own: bool,
    /// What the person did and the page did not say yet, the oldest first.
    told: VecDeque<(u64, Instant)>,
    /// How long an echo can be under way.
    echoes_for: Duration,
    /// What is there is newer than what the page said.
    is_newer: bool,
    /// The person pressed Enter, and did nothing since.
    is_entered: bool,
}

impl Heard {
    /// A page has the control for the first time.
    pub fn of(asked: u64, echoes_for: Duration) -> Self {
        Self {
            asked,
            is_own: true,
            told: VecDeque::new(),
            echoes_for,
            is_newer: false,
            is_entered: false,
        }
    }

    /// The person put this there, and the client part is told.
    pub fn tells(&mut self, value: u64, now: Instant) {
        if self.told.len() == MAX_TOLD {
            self.told.pop_front();
        }
        self.told.push_back((value, now));
        self.holds_back();
    }

    /// The person put something there that the client part is not told.
    pub fn holds_back(&mut self) {
        self.is_newer = true;
        self.is_entered = false;
    }

    pub fn enters(&mut self) {
        self.is_entered = true;
    }

    /// Whether the person pressed Enter and did nothing since.
    pub fn is_entered(&self) -> bool {
        self.is_entered
    }

    /// Whether what the page said last was its own word.
    pub fn is_own(&self) -> bool {
        self.is_own
    }

    /// What the page wants there is there now.
    pub fn is_shown(&mut self) {
        self.is_newer = false;
        self.is_entered = false;
    }

    /// The page says this.
    pub fn says(&mut self, value: u64, now: Instant) -> Word {
        if value == self.asked {
            // A page that only ever has an empty field empties it after Enter.
            return if self.is_own && self.is_entered {
                self.own(value)
            } else {
                Word::Same
            };
        }
        let echoes_for = self.echoes_for;
        let is_over = |at: Instant| now.saturating_duration_since(at) > echoes_for;
        while self.told.front().is_some_and(|(_, at)| is_over(*at)) {
            self.told.pop_front();
        }
        let Some(place) = self.told.iter().position(|(told, _)| *told == value) else {
            return self.own(value);
        };
        self.told.drain(..=place);
        self.asked = value;
        self.is_own = false;
        if self.is_newer {
            Word::Late
        } else {
            Word::Counts
        }
    }

    /// The page's own word, which always counts. What the person did before can
    /// still be echoed.
    pub fn own(&mut self, value: u64) -> Word {
        self.asked = value;
        self.is_own = true;
        self.is_shown();
        Word::Counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 1;
    const AB: u64 = 2;
    const ABC: u64 = 3;
    const OTHER: u64 = 9;
    const EMPTY: u64 = 0;
    const WITHIN: Duration = Duration::from_secs(5);

    fn field() -> (Heard, Instant) {
        (Heard::of(EMPTY, WITHIN), Instant::now())
    }

    #[test]
    fn an_echo_however_late_changes_nothing_that_was_written_since() {
        let (mut heard, now) = field();
        heard.tells(A, now);
        heard.tells(AB, now);
        assert_eq!(heard.says(A, now), Word::Late);
        heard.tells(ABC, now);
        assert_eq!(heard.says(AB, now), Word::Late);
        assert_eq!(heard.says(ABC, now), Word::Late);
        // All were answered: now one of them is the page's own.
        assert_eq!(heard.says(A, now), Word::Counts);
    }

    #[test]
    fn what_was_written_twice_is_echoed_twice() {
        let (mut heard, now) = field();
        for value in [A, AB, A, AB] {
            heard.tells(value, now);
        }
        for value in [A, AB, A, AB] {
            assert_eq!(heard.says(value, now), Word::Late);
        }
    }

    #[test]
    fn the_same_again_says_nothing() {
        let (mut heard, now) = field();
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        heard.tells(A, now);
        assert_eq!(heard.says(OTHER, now), Word::Same);
        assert_eq!(heard.says(A, now), Word::Late);
        assert_eq!(heard.says(A, now), Word::Same);
    }

    #[test]
    fn another_word_of_the_page_counts_and_what_comes_late_after_it_too() {
        let (mut heard, now) = field();
        heard.tells(A, now);
        heard.tells(AB, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        // It is the newest the page says, and nobody wrote since.
        assert_eq!(heard.says(AB, now), Word::Counts);
        heard.tells(ABC, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
    }

    #[test]
    fn after_enter_the_field_the_page_always_had_empty_is_emptied() {
        let (mut heard, now) = field();
        heard.tells(A, now);
        assert_eq!(heard.says(EMPTY, now), Word::Same);
        heard.enters();
        assert_eq!(heard.says(EMPTY, now), Word::Counts);
        // Not once the person wrote on.
        heard.tells(A, now);
        heard.enters();
        heard.tells(AB, now);
        assert_eq!(heard.says(EMPTY, now), Word::Same);
        // Nor is an echo that comes again a word of the page.
        assert_eq!(heard.says(AB, now), Word::Late);
        heard.enters();
        assert_eq!(heard.says(AB, now), Word::Same);
    }

    #[test]
    fn what_was_done_long_ago_is_no_echo_any_more() {
        let (mut heard, now) = field();
        heard.tells(A, now);
        heard.tells(AB, now + WITHIN);
        let later = now + WITHIN + Duration::from_millis(1);
        assert_eq!(heard.says(A, later), Word::Counts);
        let (mut heard, now) = field();
        heard.tells(A, now);
        heard.tells(AB, now + WITHIN);
        assert_eq!(heard.says(A, now + WITHIN), Word::Late);
    }

    #[test]
    fn what_waits_for_an_echo_has_a_bound() {
        let (mut heard, now) = field();
        for value in 100..100 + 10 * MAX_TOLD as u64 {
            heard.tells(value, now);
        }
        assert_eq!(heard.told.len(), MAX_TOLD);
    }
}
