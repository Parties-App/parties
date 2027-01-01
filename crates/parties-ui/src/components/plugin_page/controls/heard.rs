//! What a page says a field or a slider has in it, against what the person did
//! with it meanwhile.
//!
//! A page is made while the person goes on. So what it says can be the answer to
//! a letter that is three letters old, and it does not say to which. The rule is
//! the one of `docs/architecture/21-plugins.md` section 5.7:
//!
//! - What the page said before, it does not say again: nothing happens.
//! - What the person put there, and the page did not say since, is an echo while
//!   one can still come ([`Echoes`]). It stands there already, or something newer
//!   does, and that stays.
//! - Anything else is the page's own word, and counts.
//! - Once the person did nothing for a while, what the page says now is there,
//!   whatever was made of it before and whether it came again or not
//!   ([`Heard::settles_at`]). But nobody loses letters because a page is slow:
//!   what is written gives way only to a page that had it all before.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The most of what a person did that waits for an echo. The plugin hears the
/// last of what waits for it, so few of these are ever answered. An echo of what
/// was forgotten would be a word of the page's own and take letters away, so a
/// page may be this many letters behind.
const MAX_TOLD: usize = 1024;

/// How long a slider or a switch stands as the person left it while the page says
/// nothing of it. The answer may have to come from the server of the party.
pub(super) const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
/// The same of a field after an Enter that was heard: what was written there is
/// done with, and the client part that empties it is on this computer.
const ANSWERS_AFTER_ENTER: Duration = Duration::from_secs(1);

/// Until when what the page says can be an echo.
#[derive(Clone, Copy, Debug)]
pub(super) enum Echoes {
    /// For so long after the person did what it repeats.
    For(Duration),
    /// At any time until the page says what is there, for it can be as far behind
    /// as the line is slow. That much `time` after that it is not behind any more.
    UntilCaughtUp {
        time: Duration,
        /// What an empty field is known by.
        empty: u64,
    },
}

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
    /// That was its own word and no echo, or is taken for one since Enter.
    is_own: bool,
    /// What the person did and the page did not say yet, the oldest first.
    told: VecDeque<(u64, Instant)>,
    echoes: Echoes,
    /// What is there now. `None` for what is nobody's business.
    there: Option<u64>,
    /// What is there is newer than what the page said.
    is_newer: bool,
    /// The page said something else since it last said what is there.
    is_answered: bool,
    /// When the page first said what is there since that is there.
    caught_up: Option<Instant>,
    /// When the person last did something.
    acted: Option<Instant>,
    /// The person pressed Enter, which was heard, and did nothing since.
    is_entered: bool,
}

impl Heard {
    /// A page has the control for the first time.
    pub fn of(asked: u64, echoes: Echoes) -> Self {
        Self {
            asked,
            is_own: true,
            told: VecDeque::new(),
            echoes,
            there: Some(asked),
            is_newer: false,
            is_answered: false,
            caught_up: None,
            acted: None,
            is_entered: false,
        }
    }

    /// The person put something there, and the client part is told `value`: that, or
    /// as much of it as it takes.
    pub fn tells(&mut self, there: u64, value: u64, now: Instant) {
        self.remembers(value, now);
        self.puts(Some(there), now);
    }

    fn remembers(&mut self, value: u64, now: Instant) {
        if self.told.len() == MAX_TOLD {
            self.told.pop_front();
        }
        self.told.push_back((value, now));
    }

    /// The person put something there that the client part is not told.
    pub fn holds_back(&mut self, now: Instant) {
        self.puts(None, now);
    }

    fn puts(&mut self, there: Option<u64>, now: Instant) {
        self.there = there;
        self.acted = Some(now);
        self.caught_up = None;
        self.is_newer = true;
        self.is_entered = false;
    }

    /// The person pressed Enter, and `value` was heard. It can come back as what is
    /// written does, also where it was the page that had put it there. When the page
    /// has the field empty by then, that is its own word from now on, also where the
    /// person had emptied it before: one that empties it again says nothing new, and
    /// so nothing.
    pub fn enters(&mut self, value: u64, now: Instant) {
        self.remembers(value, now);
        self.is_own |= self.is_empty(self.asked);
        self.acted = Some(now);
        self.is_entered = true;
    }

    fn is_empty(&self, value: u64) -> bool {
        matches!(self.echoes, Echoes::UntilCaughtUp { empty, .. } if empty == value)
    }

    /// The person let go of it.
    pub fn lets_go(&mut self, now: Instant) {
        self.acted = Some(now);
    }

    /// When what the page says is to be there, if the person does nothing until
    /// then. `None` when it is there, and when it is not to be.
    pub fn settles_at(&self) -> Option<Instant> {
        if self.there == Some(self.asked) {
            return None;
        }
        match self.echoes {
            Echoes::For(time) if self.is_answered => Some(self.acted? + time),
            Echoes::For(_) => Some(self.acted? + ANSWERS_WITHIN),
            // The page said nothing of what is written. It can be one that does not
            // repeat it, and after Enter the person is done with that.
            Echoes::UntilCaughtUp { .. } if self.is_own => {
                let entered = self.acted.filter(|_| self.is_entered);
                Some(entered? + ANSWERS_AFTER_ENTER)
            }
            Echoes::UntilCaughtUp { time, .. } => Some(self.caught_up? + time),
        }
    }

    pub fn is_there(&self, value: u64) -> bool {
        self.there == Some(value)
    }

    /// Whether the person pressed Enter and did nothing since.
    pub fn is_entered(&self) -> bool {
        self.is_entered
    }

    /// Whether what the page said last was its own word.
    pub fn is_own(&self) -> bool {
        self.is_own
    }

    /// What the page says is there now.
    pub fn is_shown(&mut self) {
        self.there = Some(self.asked);
        self.is_answered = false;
        self.is_newer = false;
        self.is_entered = false;
    }

    /// The page says this.
    pub fn says(&mut self, value: u64, now: Instant) -> Word {
        let is_there = self.is_there(value);
        if is_there {
            self.caught_up.get_or_insert(now);
        }
        if value == self.asked {
            // A page that only ever has an empty field empties it after Enter.
            return if self.is_own && self.is_entered {
                self.own(value)
            } else {
                Word::Same
            };
        }
        self.forgets(now);
        let Some(place) = self.told.iter().position(|(told, _)| *told == value) else {
            return self.own(value);
        };
        // An empty field can be the answer to an Enter of before, and then all that
        // was told is still to come.
        if !self.is_empty(value) {
            self.told.drain(..=place);
        }
        self.asked = value;
        self.is_own = false;
        self.is_answered = !is_there;
        if self.is_newer && (is_there || !self.is_right_by_now(now)) {
            Word::Late
        } else {
            Word::Counts
        }
    }

    /// Of a slider no echo comes any more of what was done long ago.
    fn forgets(&mut self, now: Instant) {
        if let Echoes::For(time) = self.echoes {
            let is_over = |at| now.saturating_duration_since(at) > time;
            while self.told.front().is_some_and(|(_, at)| is_over(*at)) {
                self.told.pop_front();
            }
        }
    }

    /// The page had caught up so long ago that what it says counts.
    fn is_right_by_now(&self, now: Instant) -> bool {
        let Echoes::UntilCaughtUp { time, .. } = self.echoes else {
            return false;
        };
        let since = |at| now.saturating_duration_since(at);
        self.caught_up.is_some_and(|at| since(at) > time)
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
    const MOMENT: Duration = Duration::from_millis(1);

    fn field() -> (Heard, Instant) {
        let echoes = Echoes::UntilCaughtUp {
            time: WITHIN,
            empty: EMPTY,
        };
        (Heard::of(EMPTY, echoes), Instant::now())
    }

    fn slider() -> (Heard, Instant) {
        (Heard::of(EMPTY, Echoes::For(WITHIN)), Instant::now())
    }

    /// Something all of which is told.
    fn writes(heard: &mut Heard, value: u64, now: Instant) {
        heard.tells(value, value, now);
    }

    #[test]
    fn an_echo_however_late_changes_nothing_that_was_written_since() {
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        writes(&mut heard, AB, now);
        assert_eq!(heard.says(A, now), Word::Late);
        writes(&mut heard, ABC, now);
        assert_eq!(heard.says(AB, now), Word::Late);
        assert_eq!(heard.says(ABC, now), Word::Late);
        // All were answered: now one of them is the page's own.
        assert_eq!(heard.says(A, now), Word::Counts);
    }

    /// An empty page that answers Enter looks like an echo of the person emptying the
    /// field since, and the letters before that are on their way.
    #[test]
    fn what_was_written_before_the_field_was_emptied_is_still_an_echo() {
        let (mut heard, now) = field();
        writes(&mut heard, OTHER, now);
        assert_eq!(heard.says(OTHER, now), Word::Late);
        heard.enters(OTHER, now);
        for value in [A, EMPTY] {
            writes(&mut heard, value, now);
        }
        assert_eq!(heard.says(EMPTY, now), Word::Late);
        writes(&mut heard, AB, now);
        for value in [A, EMPTY, AB] {
            assert_eq!(heard.says(value, now), Word::Late);
        }
    }

    #[test]
    fn what_was_written_twice_is_echoed_twice() {
        let (mut heard, now) = field();
        for value in [A, AB, A, AB] {
            writes(&mut heard, value, now);
        }
        for value in [A, AB, A, AB] {
            assert_eq!(heard.says(value, now), Word::Late);
        }
    }

    #[test]
    fn the_same_again_says_nothing() {
        let (mut heard, now) = field();
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        writes(&mut heard, A, now);
        assert_eq!(heard.says(OTHER, now), Word::Same);
        assert_eq!(heard.says(A, now), Word::Late);
        assert_eq!(heard.says(A, now), Word::Same);
    }

    #[test]
    fn another_word_of_the_page_counts_and_what_comes_late_after_it_too() {
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        writes(&mut heard, AB, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        // It is the newest the page says, and nobody wrote since.
        assert_eq!(heard.says(AB, now), Word::Counts);
        writes(&mut heard, ABC, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
    }

    #[test]
    fn after_enter_the_field_the_page_always_had_empty_is_emptied() {
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        assert_eq!(heard.says(EMPTY, now), Word::Same);
        heard.enters(A, now);
        assert_eq!(heard.says(EMPTY, now), Word::Counts);
        // Not once the person wrote on.
        writes(&mut heard, A, now);
        heard.enters(A, now);
        writes(&mut heard, AB, now);
        assert_eq!(heard.says(EMPTY, now), Word::Same);
        // Nor is an echo that comes again a word of the page.
        assert_eq!(heard.says(AB, now), Word::Late);
        heard.enters(AB, now);
        assert_eq!(heard.says(AB, now), Word::Same);
    }

    #[test]
    fn where_a_slider_was_long_ago_is_no_echo_any_more() {
        let (mut heard, now) = slider();
        writes(&mut heard, A, now);
        writes(&mut heard, AB, now + WITHIN);
        let later = now + WITHIN + MOMENT;
        assert_eq!(heard.says(A, later), Word::Counts);
        let (mut heard, now) = slider();
        writes(&mut heard, A, now);
        writes(&mut heard, AB, now + WITHIN);
        assert_eq!(heard.says(A, now + WITHIN), Word::Late);
    }

    #[test]
    fn a_page_that_is_behind_repeats_letters_however_late_it_is() {
        let (mut heard, now) = field();
        for value in [A, AB, ABC] {
            writes(&mut heard, value, now);
        }
        let hour = Duration::from_secs(3600);
        for (times, value) in [(1, A), (2, AB), (3, ABC)] {
            assert_eq!(heard.says(value, now + times * hour), Word::Late);
            assert_eq!(heard.settles_at(), None);
        }
    }

    /// Of "cat", "cats" and "cat" again it says the first, and then it is as if it
    /// had heard them all.
    #[test]
    fn a_page_that_caught_up_can_be_behind_for_a_while_and_then_not() {
        let caught_up = || {
            let (mut heard, now) = field();
            for value in [A, AB, A] {
                writes(&mut heard, value, now);
            }
            let late = now + 2 * WITHIN;
            assert_eq!(heard.says(A, late), Word::Late);
            (heard, late)
        };
        let (mut heard, at) = caught_up();
        assert_eq!(heard.says(A, at + MOMENT), Word::Same);
        assert_eq!(heard.says(AB, at + WITHIN), Word::Late);
        assert_eq!(heard.settles_at(), Some(at + WITHIN));
        // It was the letter before, and now it is what is there.
        assert_eq!(heard.says(A, at + WITHIN + MOMENT), Word::Late);
        assert_eq!(heard.settles_at(), None);
        let (mut heard, at) = caught_up();
        assert_eq!(heard.says(AB, at + WITHIN + MOMENT), Word::Counts);
        // Whoever writes on is ahead of it again.
        let (mut heard, at) = caught_up();
        writes(&mut heard, ABC, at + WITHIN);
        assert_eq!(heard.says(AB, at + 3 * WITHIN), Word::Late);
        assert_eq!(heard.settles_at(), None);
    }

    #[test]
    fn what_waits_for_an_echo_has_a_bound() {
        let (mut heard, now) = field();
        let all = 10 * MAX_TOLD as u64;
        for value in 1..=all {
            writes(&mut heard, value, now);
        }
        assert_eq!(heard.told.len(), MAX_TOLD);
        // That far behind a page takes nothing away.
        let first = all - MAX_TOLD as u64 + 1;
        assert_eq!(heard.says(first, now), Word::Late);
    }

    #[test]
    fn what_was_taken_for_an_echo_of_a_slider_counts_in_the_end() {
        let (mut heard, now) = slider();
        for value in [A, AB, A] {
            writes(&mut heard, value, now);
        }
        // It is what is there, and then it is not.
        assert_eq!(heard.says(A, now), Word::Late);
        assert_eq!(heard.settles_at(), None);
        assert_eq!(heard.says(AB, now), Word::Late);
        assert_eq!(heard.settles_at(), Some(now + WITHIN));
        // Counted from the last that was done.
        let later = now + Duration::from_secs(2);
        writes(&mut heard, ABC, later);
        assert_eq!(heard.settles_at(), Some(later + WITHIN));
        heard.is_shown();
        assert_eq!(heard.settles_at(), None);
    }

    #[test]
    fn a_slider_the_page_did_not_answer_goes_back() {
        let (mut heard, now) = (Heard::of(EMPTY, Echoes::For(MOMENT)), Instant::now());
        assert_eq!(heard.settles_at(), None);
        writes(&mut heard, A, now);
        assert_eq!(heard.settles_at(), Some(now + ANSWERS_WITHIN));
        heard.lets_go(now + MOMENT);
        assert_eq!(heard.settles_at(), Some(now + MOMENT + ANSWERS_WITHIN));
        // There is what the page says: nothing is left to be done.
        writes(&mut heard, EMPTY, now);
        assert_eq!(heard.settles_at(), None);
    }

    /// A page that was right long ago can be behind again with what follows.
    #[test]
    fn an_echo_is_one_however_long_ago_the_page_had_caught_up() {
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        assert_eq!(heard.says(OTHER, now), Word::Same);
        assert_eq!(heard.says(A, now + 2 * WITHIN), Word::Counts);
        assert!(!heard.is_own());
        writes(&mut heard, AB, now + 2 * WITHIN);
        heard.enters(AB, now + 2 * WITHIN);
        assert_eq!(heard.settles_at(), None);
    }

    /// It was the page's own, and comes back for the Enter after the person wrote on.
    #[test]
    fn what_was_entered_comes_back_as_an_echo_whoever_had_put_it_there() {
        let (mut heard, now) = field();
        assert_eq!(heard.says(A, now), Word::Counts);
        heard.enters(A, now);
        assert_eq!(heard.says(OTHER, now), Word::Counts);
        writes(&mut heard, AB, now);
        assert_eq!(heard.says(A, now), Word::Late);
    }

    #[test]
    fn letters_the_page_did_not_answer_go_only_after_enter() {
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        assert_eq!(heard.settles_at(), None);
        heard.enters(A, now + WITHIN);
        let after_enter = now + WITHIN + ANSWERS_AFTER_ENTER;
        assert_eq!(heard.settles_at(), Some(after_enter));
        // So it is for one that was emptied by the person, and not by the page.
        let (mut heard, now) = field();
        for value in [A, EMPTY] {
            writes(&mut heard, value, now);
            assert_eq!(heard.says(value, now), Word::Late);
        }
        writes(&mut heard, AB, now);
        assert_eq!(heard.settles_at(), None);
        heard.enters(AB, now);
        assert_eq!(heard.settles_at(), Some(now + ANSWERS_AFTER_ENTER));
        // A page that repeats them is behind, also after Enter.
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        writes(&mut heard, AB, now);
        assert_eq!(heard.says(A, now), Word::Late);
        heard.enters(AB, now);
        assert_eq!(heard.settles_at(), None);
    }

    /// The page takes less than it did when the person wrote all of it, or there is
    /// something that it is not told.
    #[test]
    fn a_page_that_knows_a_part_never_caught_up() {
        let (mut heard, now) = field();
        heard.tells(ABC, AB, now);
        assert_eq!(heard.says(AB, now), Word::Late);
        assert_eq!(heard.settles_at(), None);
        let (mut heard, now) = field();
        writes(&mut heard, A, now);
        heard.holds_back(now);
        assert_eq!(heard.says(A, now), Word::Late);
        assert_eq!(heard.settles_at(), None);
    }
}
