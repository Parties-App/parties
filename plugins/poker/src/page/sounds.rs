//! What one hears: a card, chips, and that it is one's turn.
//!
//! Cards and chips go with the [`Film`](super::motion::Film): each is heard when
//! what it is of begins to move, so none of them tells how a hand ended before
//! the page does. "Your turn" goes by the turn alone, comes before the others
//! where there is no room for all, and is the only one while nobody sees the page.

use std::collections::VecDeque;

use super::motion::{DEAL_EACH_MS, End, Look, Spot};
use crate::talk::Turn;

const TURN: &str = "sounds/turn.wav";

/// Cards and chips are so many in a second, which leaves "your turn" one of the
/// four a client takes.
const MOST_BEFORE_A_TURN: usize = 3;
const SECOND_MS: u64 = 1_000;
/// A turn the client did not take is tried again so soon. That is when it takes
/// one more of a page that is seen; of another it may take ten seconds.
const AGAIN_MS: u64 = 250;
/// What should have been heard longer ago than this is not heard any more.
const LATE_MS: u64 = 300;

/// A sound of what moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Note {
    Card,
    Chips,
}

impl Note {
    const fn file(self) -> &'static str {
        match self {
            Self::Card => "sounds/card.wav",
            Self::Chips => "sounds/chips.wav",
        }
    }
}

/// The sounds of a film, each at its moment.
#[derive(Default)]
pub struct Notes(VecDeque<(u64, Note)>);

impl Notes {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// This look begins then. What began before now is not heard.
    pub fn of(&mut self, look: &Look, begins_ms: u64, now_ms: u64) {
        let notes = notes_of(look).into_iter();
        let notes = notes.map(|(after, note)| (begins_ms + after, note));
        self.0.extend(notes.filter(|(at, _)| *at >= now_ms));
    }

    /// Nothing moves: what there is to hear is heard at once, and only once.
    pub fn all_now(&mut self, now_ms: u64) {
        for (at, _) in &mut self.0 {
            *at = now_ms;
        }
    }

    pub fn next(&self) -> Option<u64> {
        self.0.front().map(|(at, _)| *at)
    }

    /// What is to be heard by now, each of a kind once.
    pub fn take(&mut self, now_ms: u64) -> Vec<Note> {
        let mut due = Vec::new();
        while let Some((at, note)) = self.0.pop_front_if(|(at, _)| *at <= now_ms) {
            if now_ms - at <= LATE_MS && !due.contains(&note) {
                due.push(note);
            }
        }
        due
    }
}

/// What is heard of a look, and how long after it began.
fn notes_of(look: &Look) -> Vec<(u64, Note)> {
    // The blinds are put down while the cards come, and are not heard.
    if let Some(first) = look.dealt.first() {
        let rounds = look.dealt.iter().enumerate();
        let rounds = rounds.filter(|(_, seat)| *seat == first);
        return rounds
            .map(|(before, _)| (before as u64 * u64::from(DEAL_EACH_MS), Note::Card))
            .collect();
    }
    let goes = |is_from: fn(Spot) -> bool| {
        let mut piles = look.piles.iter();
        piles.any(|pile| pile.from.is_some_and(is_from))
    };
    let is_bet = goes(|from| matches!(from, Spot::Plate(_)));
    let is_won = look.end == End::Pays && goes(|from| from == Spot::Pot);
    let card = (look.fresh > 0).then_some((0, Note::Card));
    let chips = (is_bet || is_won).then_some((0, Note::Chips));
    card.into_iter().chain(chips).collect()
}

/// What the client took of the page.
#[derive(Default)]
pub struct Sounds {
    /// The turn that was heard last.
    turn: Option<Turn>,
    /// When the last of all were, no more than cards and chips go by.
    last: VecDeque<u64>,
}

impl Sounds {
    /// Plays what is to be heard now: `turn` is the one the user has. `cue`
    /// answers whether the client took the sound.
    pub fn play(
        &mut self,
        notes: &[Note],
        turn: Option<Turn>,
        (now_ms, is_seen): (u64, bool),
        mut cue: impl FnMut(&str) -> bool,
    ) {
        if self.is_to_come(turn) && cue(TURN) {
            self.turn = turn;
            self.took(now_ms);
        }
        for note in notes.iter().filter(|_| is_seen) {
            if self.leaves_a_turn_its_place(now_ms) && cue(note.file()) {
                self.took(now_ms);
            }
        }
    }

    /// When to try this turn again, if it was not heard yet.
    pub fn again_at(&self, turn: Option<Turn>, now_ms: u64) -> Option<u64> {
        self.is_to_come(turn).then_some(now_ms + AGAIN_MS)
    }

    fn is_to_come(&self, turn: Option<Turn>) -> bool {
        turn.is_some() && turn != self.turn
    }

    fn leaves_a_turn_its_place(&self, now_ms: u64) -> bool {
        let is_full = self.last.len() == MOST_BEFORE_A_TURN;
        let first = self.last.front().filter(|_| is_full);
        first.is_none_or(|at| at + SECOND_MS <= now_ms)
    }

    fn took(&mut self, now_ms: u64) {
        if self.last.len() == MOST_BEFORE_A_TURN {
            self.last.pop_front();
        }
        self.last.push_back(now_ms);
    }
}

#[cfg(test)]
mod tests;
