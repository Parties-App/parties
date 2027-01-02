//! What happens when a time is over, and when the next one is.

use std::fmt;

use parties_plugin::MemberId;
use parties_plugin::text::timed;
use poker_rules::{BadRandomness, Deck, SetupError};

use super::{PAUSE_MS, SEAT_KEPT_MS, TELL_EACH_MS, Table};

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
    /// Somebody was away for too long.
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
                    table.next_hand = None;
                    let dealt = match shuffle() {
                        Ok(deck) => table.deal(&deck, now).map_err(NotDealt::Setup),
                        Err(error) => Err(NotDealt::Deck(error)),
                    };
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

    /// Who is away, and until when their seat is kept.
    fn seats_kept(&self) -> impl Iterator<Item = (MemberId, u64)> {
        self.session
            .sitting()
            .filter(|(_, place)| !place.leaves)
            .filter_map(|(person, place)| Some((person.member, place.away_since? + SEAT_KEPT_MS)))
    }

    /// Two who can play have a hand before them, and fewer have none. The time
    /// of the blinds runs with it.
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
        let runs = self.hand_runs() || self.next_hand.is_some();
        self.counted_to = runs.then_some(now);
    }
}
