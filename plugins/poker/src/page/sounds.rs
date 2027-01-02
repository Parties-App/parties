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

/// A client plays so many sounds of a page in a second.
const MOST_A_SECOND: usize = 4;
/// Cards and chips leave one of them for "your turn".
const MOST_BEFORE_A_TURN: usize = MOST_A_SECOND - 1;
const SECOND_MS: u64 = 1_000;
/// A client plays one sound in ten seconds of a page nobody sees. It counts them
/// by another clock.
const UNSEEN_EACH_MS: u64 = 10_200;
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

/// What the page asked its client to play.
#[derive(Default)]
pub struct Sounds {
    /// The turn that was heard last.
    turn: Option<Turn>,
    /// When the last of them were, no more than there are in a second.
    last: VecDeque<u64>,
    /// When the last one was that nobody saw the page with.
    unseen_ms: Option<u64>,
}

impl Sounds {
    /// Plays what is to be heard now: `turn` is the one the user has.
    pub fn play(
        &mut self,
        notes: &[Note],
        turn: Option<Turn>,
        (now_ms, is_seen): (u64, bool),
        mut cue: impl FnMut(&str),
    ) {
        if self.turn_at(turn, is_seen).is_some_and(|at| at <= now_ms) {
            self.turn = turn;
            self.plays(now_ms, is_seen);
            cue(TURN);
        }
        for note in notes.iter().filter(|_| is_seen) {
            if self.in_the_second(now_ms) < MOST_BEFORE_A_TURN {
                self.plays(now_ms, is_seen);
                cue(note.file());
            }
        }
    }

    /// From when on this turn can be heard, if it was not yet.
    pub fn turn_at(&self, turn: Option<Turn>, is_seen: bool) -> Option<u64> {
        if turn.is_none() || turn == self.turn {
            return None;
        }
        let is_full = self.last.len() == MOST_A_SECOND;
        let second = self.last.front().filter(|_| is_full);
        let second = second.map_or(0, |first| first + SECOND_MS);
        let unseen = self.unseen_ms.filter(|_| !is_seen);
        Some(second.max(unseen.map_or(0, |last| last + UNSEEN_EACH_MS)))
    }

    fn in_the_second(&self, now_ms: u64) -> usize {
        let within = |at: &&u64| now_ms < **at + SECOND_MS;
        self.last.iter().filter(within).count()
    }

    fn plays(&mut self, now_ms: u64, is_seen: bool) {
        if self.last.len() == MOST_A_SECOND {
            self.last.pop_front();
        }
        self.last.push_back(now_ms);
        if !is_seen {
            self.unseen_ms = Some(now_ms);
        }
    }
}

#[cfg(test)]
mod tests;
