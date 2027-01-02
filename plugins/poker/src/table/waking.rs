//! What happens when a time is over, and when the next one is.

use std::fmt;

use parties_plugin::MemberId;
use parties_plugin::text::{Timed, timed};
use poker_rules::{BadRandomness, Deck, SEATS, SetupError};

use super::{Clock, PAUSE_MS, SEAT_KEPT_MS, TELL_EACH_MS, Table};
use crate::session::{Person, Place};

/// Why a hand did not start. It is tried again after [`PAUSE_MS`].
#[derive(Debug)]
pub enum NotDealt {
    Deck(BadRandomness),
    Setup(SetupError),
}

impl fmt::Display for NotDealt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no hand could be dealt: ")?;
        match self {
            Self::Deck(error) => error.fmt(f),
            Self::Setup(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NotDealt {}

/// Something whose time has come.
enum Due {
    /// Whoever is next did not act.
    Turn,
    /// The end of a hand was shown.
    Shown,
    /// Somebody was away or without chips for too long.
    Seat(MemberId),
    /// The next hand starts.
    Hand,
}

impl Table {
    /// Does everything whose time has come. `shuffle` is asked for the deck of
    /// a hand when one starts.
    pub fn wake(
        &mut self,
        now: u64,
        mut shuffle: impl FnMut() -> Result<Deck, BadRandomness>,
    ) -> Result<(), NotDealt> {
        let mut done = Ok(());
        // Whatever is due sets its next time behind now, or is over with it.
        while let Some(due) = self.due(now) {
            self.change(now, |table| match due {
                Due::Turn => table.let_turn_pass(now),
                Due::Shown => {
                    table.playing = None;
                    table.news.other = true;
                }
                Due::Seat(member) => table.leave(member, now),
                Due::Hand => {
                    let dealt = match shuffle() {
                        Ok(deck) => table.deal(&deck, now).map_err(NotDealt::Setup),
                        Err(error) => Err(NotDealt::Deck(error)),
                    };
                    table.next_hand = None;
                    if let Err(error) = dealt {
                        done = Err(error);
                    }
                }
            });
        }
        done
    }

    /// When something happens by itself, or there is something to tell. None
    /// when the table waits for somebody to do something.
    pub fn next_moment(&self) -> Option<u64> {
        let playing = self.playing.as_ref().map(|playing| playing.time.end_ms);
        let next_hand = self.next_hand.map(|time| time.end_ms);
        let telling = self.news.other.then(|| self.news.told_at + TELL_EACH_MS);
        let seats = self.seats_kept().map(|(_, until)| until);
        let others = [playing, next_hand, telling].into_iter().flatten();
        seats.chain(others).min()
    }

    fn due(&self, now: u64) -> Option<Due> {
        if let Some(playing) = &self.playing
            && playing.time.end_ms <= now
        {
            let is_over = playing.hand.is_over();
            return Some(if is_over { Due::Shown } else { Due::Turn });
        }
        let mut seats = self.seats_kept();
        if let Some((member, _)) = seats.find(|(_, until)| *until <= now) {
            return Some(Due::Seat(member));
        }
        let starts = self.next_hand.is_some_and(|time| time.end_ms <= now);
        starts.then_some(Due::Hand)
    }

    /// Whose seat is kept, and until when: who is away, and who has no chips.
    fn seats_kept(&self) -> impl Iterator<Item = (MemberId, u64)> {
        // Whether the time of who is out runs on depends on who won, and a seat
        // that is free all at once would tell it before the cards do.
        let shown = self.playing.as_ref().filter(|_| !self.hand_runs());
        let shown = shown.map_or(0, |playing| playing.time.end_ms);
        let sitting = self.session.sitting();
        let sitting = sitting.filter(|(_, place)| !place.leaves);
        sitting.filter_map(move |(person, place)| {
            let away = place.away_since.map(|since| since + SEAT_KEPT_MS);
            // One that stands still can be over already.
            let out = self.out(person, place);
            let out =
                out.filter(|time| time.paused_at_ms.is_none() || time.end_ms <= self.clock.at);
            let out = out.map(|time| time.end_ms.max(shown));
            let until = away.into_iter().chain(out).min()?;
            Some((person.member, until))
        })
    }

    /// For how long the seat of somebody without chips is kept. None when they
    /// have some. What they bet in a hand that runs is theirs until it is over.
    pub(super) fn out(&self, person: &Person, place: &Place) -> Option<Timed> {
        let start = self.clock.at.saturating_sub(place.out_ms);
        let time = timed(start, start + SEAT_KEPT_MS);
        (person.chips == 0).then(|| match self.out_runs() {
            true => time,
            false => time.paused_at(self.clock.at),
        })
    }

    /// Whether the time of those without chips runs: while others can play, and
    /// while no seat is free for somebody who could.
    fn out_runs(&self) -> bool {
        self.clock.runs || self.session.sitting().count() == SEATS
    }

    /// Counts the time up to now, if it runs.
    pub(super) fn count_time(&mut self, now: u64) {
        let passed = now.saturating_sub(self.clock.at);
        self.clock.at += passed;
        if self.clock.runs {
            self.session.level_ms += passed;
        }
        if !self.out_runs() {
            return;
        }
        for person in &mut self.session.people {
            if let Some(place) = person.place.as_mut().filter(|_| person.chips == 0) {
                place.out_ms += passed;
            }
        }
    }

    /// Two who can play have a hand before them, and fewer have none. The time
    /// runs with it.
    pub(super) fn plan(&mut self, now: u64) {
        let can_play = self
            .session
            .sitting()
            .filter(|(person, _)| person.can_play());
        if self.hand_runs() || can_play.count() < 2 {
            if self.next_hand.take().is_some() {
                self.news.other = true;
            }
        } else if self.next_hand.is_none() {
            let shown = self.playing.as_ref().map(|playing| playing.time.end_ms);
            let start = shown.unwrap_or(0).max(now + PAUSE_MS);
            self.next_hand = Some(timed(now, start));
            self.news.other = true;
        }
        self.clock.runs = self.hand_runs() || self.next_hand.is_some();
    }
}

impl Clock {
    /// A time that was reckoned from `at` stands still with this one.
    pub(super) fn reckon(&self, time: Timed) -> Timed {
        if self.runs {
            time
        } else {
            time.paused_at(self.at)
        }
    }
}
