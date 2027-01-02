//! What a page is told.

use std::collections::BTreeSet;

use parties_plugin::text::{Message, timed};
use parties_plugin::{MemberId, ViewId};
use poker_rules::{Happened, Viewer};

use super::playing::Playing;
use super::{SEAT_KEPT_MS, TELL_EACH_MS, Table};
use crate::session::{Person, Place};
use crate::talk::{
    Away, Balance, HandState, MAX_WATCHERS_NAMED, Next, SessionState, Sitting, State, Terms,
    Watchers, You, line,
};

/// What the pages of a table are told at one moment. Most of it is the same for
/// everybody and made once: there can be hundreds of pages.
pub struct Telling<'a> {
    table: &'a Table,
    happened: Happened,
    to_a_watcher: State,
}

impl Telling<'_> {
    /// What one member is told, and nobody else.
    pub fn to(&self, member: MemberId) -> State {
        let mut state = self.to_a_watcher.clone();
        state.you = You {
            sit_down: self.table.may_sit_down(member),
            buy_in: self.table.may_buy_in(member),
            play_again: self.table.may_play_again(member),
        };
        if let (Some(hand), Some(playing)) = (&mut state.hand, &self.table.playing) {
            hand.seen = playing.hand.seen_by(&self.happened, playing.viewer(member));
        }
        state
    }
}

impl Table {
    /// Whether everybody is to be told now. A hand that goes on does not wait;
    /// anything else may have to ([`TELL_EACH_MS`]).
    pub fn is_news_due(&self, now: u64) -> bool {
        self.news.hand || (self.news.other && now >= self.news.told_at + TELL_EACH_MS)
    }

    /// Everybody was told.
    pub fn told(&mut self, now: u64) {
        self.news.happened = Happened::nothing();
        self.news.hand = false;
        self.news.other = false;
        self.news.told_at = now;
    }

    pub fn pages(&self) -> impl Iterator<Item = (ViewId, MemberId)> {
        self.pages.iter().map(|(page, member)| (*page, *member))
    }

    /// What to tell the pages now: everything as it is, and what happened in the
    /// hand since everybody was told. That never waits for anything
    /// ([`Self::is_news_due`]), so a page that was opened just now is not told of
    /// what it did not see.
    /// It says the same whenever it is asked, until something happens.
    pub fn telling(&self) -> Telling<'_> {
        let happened = &self.news.happened;
        Telling {
            table: self,
            happened: happened.clone(),
            to_a_watcher: self.state(happened),
        }
    }

    /// The line under the channel. Everybody sees it, and beside the page too: as
    /// long as the end of a hand is shown it does not say whether another one
    /// follows, for that depends on who won. What it waits for it says when the
    /// table is woken at the end of that time.
    pub fn line(&self) -> Message {
        let turn = self.playing.as_ref().and_then(Playing::next);
        let shown = self.playing.as_ref().filter(|_| !self.hand_runs());
        let next = shown.map_or_else(|| self.next(), |playing| Next::Hand(playing.time));
        line(self.session.sitting().count(), turn, &next)
    }

    /// For somebody who watches, and may press nothing.
    fn state(&self, happened: &Happened) -> State {
        State {
            turn: self.turn(),
            seats: self.seats(),
            hand: self.playing.as_ref().map(|playing| HandState {
                seen: playing.hand.seen_by(happened, Viewer::Watcher),
                players: playing.players.clone(),
                time: playing.time,
                run_out: playing.run_out,
            }),
            next: self.next(),
            terms: Terms {
                stack: self.settings.stack,
                buy_in_again: self.settings.buy_in_again,
                blinds: self.blinds(),
                growth: self.growth(),
            },
            session: SessionState {
                since_ms: self.session.since_ms,
                hands: self.session.hands,
                people: self.session.people.iter().map(balance).collect(),
            },
            watchers: self.watchers(),
            you: You {
                sit_down: false,
                buy_in: false,
                play_again: false,
            },
        }
    }

    fn seats(&self) -> Vec<Sitting> {
        let sitting = |(person, place): (&Person, &Place)| Sitting {
            seat: place.seat,
            member: person.member,
            chips: self.in_front_of(person, place),
            away: place.away_since.map(|since| Away {
                kept: timed(since, since + SEAT_KEPT_MS),
                has_page: self.pages.values().any(|member| *member == person.member),
            }),
            out: self.out(person, place),
            leaves: place.leaves,
        };
        let mut seats: Vec<_> = self.session.sitting().map(sitting).collect();
        seats.sort_unstable_by_key(|sitting| sitting.seat);
        seats
    }

    /// What is left of their chips in the hand that runs, or else all of them.
    fn in_front_of(&self, person: &Person, place: &Place) -> u64 {
        let playing = self.playing.as_ref().filter(|_| self.hand_runs());
        let in_hand = playing.and_then(|playing| {
            let mut stacks = playing.hand.stacks();
            stacks.find(|(seat, _)| *seat == place.seat)
        });
        // In a hand that runs nobody else sits where somebody plays.
        in_hand.map_or(person.chips, |(_, chips)| chips)
    }

    fn next(&self) -> Next {
        match self.next_hand {
            _ if self.hand_runs() => Next::Turn,
            Some(time) => Next::Hand(time),
            None if self.is_game_over() => Next::Game,
            None => Next::Players,
        }
    }

    fn watchers(&self) -> Watchers {
        let all: BTreeSet<_> = self.pages.values().copied().collect();
        let sitting: BTreeSet<_> = self.session.sitting().map(|(one, _)| one.member).collect();
        let watchers: Vec<_> = all.difference(&sitting).copied().collect();
        Watchers {
            count: watchers.len() as u32,
            members: watchers.into_iter().take(MAX_WATCHERS_NAMED).collect(),
        }
    }
}

fn balance(person: &Person) -> Balance {
    Balance {
        member: person.member,
        chips: person.balance(),
        buy_ins: person.buy_ins,
        bought_in: person.bought_in,
    }
}
