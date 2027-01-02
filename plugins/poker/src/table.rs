//! One table with nine seats: who sits, whose turn it is, and what happens by
//! itself when a time is over.
//!
//! It is told what happens and when, and has no clock, no party and no files.
//! Whoever holds it asks after every call what came of it: whether something is
//! to be kept ([`Table::take_unsaved`]), whether everybody is to be told
//! ([`Table::is_news_due`]), and when it wants to be woken
//! ([`Table::next_moment`]).
//!
//! # Somebody who is away
//!
//! Who has no page open any more, or let two turns pass in a row, is away. They
//! are dealt no new hand and keep the seat for five minutes. In a hand that
//! runs they have the time to act like everybody. A page that is opened, or
//! anything they press, brings them back. The turns they let pass are forgotten
//! only when they act in one: who comes back and lets one more pass is away.
//!
//! # Somebody who has no chips
//!
//! They keep the seat for five minutes in which others can play, to buy in, and
//! then they watch. While nobody can play the time stands still, so those who
//! wait for somebody to press "Play again" wait at the table. Only when all
//! seats are taken does it run then too, or nobody new could ever come. A time
//! that is over while the end of a hand is shown takes the seat at the end of
//! that: whether it runs on is a matter of who won.

mod blinds;
mod playing;
mod seats;
mod telling;
mod waking;

use std::collections::BTreeMap;

use parties_plugin::text::Timed;
use parties_plugin::{MemberId, ViewId};
use poker_rules::Happened;

use crate::session::Session;
use crate::settings::Settings;
use crate::talk::{Act, Press};
use playing::Playing;

/// Between the moment in which two can play and their first hand, and for how
/// long the end of a hand is shown at least.
pub const PAUSE_MS: u64 = 5_000;
/// How much longer the end of a hand is shown for each pot after the first:
/// the page gives them away one after the other.
pub const EACH_POT_MS: u64 = 1_500;
/// And for each time cards came on the table with nobody left to bet, which a
/// page is told all at once.
pub const EACH_STREET_MS: u64 = 1_000;
/// For how long the seat of somebody who is away or has no chips is kept.
pub const SEAT_KEPT_MS: u64 = 5 * 60_000;
/// So many turns in a row that somebody let pass, and they are away.
pub const MISSED_TURNS: u32 = 2;
/// What is no step of a hand is told everybody once in this time: who sits
/// down, comes or goes can be somebody who does so all the time.
pub const TELL_EACH_MS: u64 = 1_000;

pub struct Table {
    session: Session,
    settings: Settings,
    /// The open pages and whose they are.
    pages: BTreeMap<ViewId, MemberId>,
    /// The hand that runs, or the last one while its end is shown.
    playing: Option<Playing>,
    /// The number of the last hand ([`Turn::hand`](crate::talk::Turn::hand)).
    hand: u64,
    /// How often somebody acted in it.
    turns: u32,
    /// When the next hand starts.
    next_hand: Option<Timed>,
    clock: Clock,
    news: News,
    is_unsaved: bool,
}

/// The time in which there is play: a hand runs, or is about to start.
///
/// Everything that is counted in it ([`Session::level_ms`],
/// [`Place::out_ms`](crate::session::Place)) is counted up to `at`. So a moment
/// that follows from it is reckoned from there, and not from the present, which
/// may be later: states are also told when nothing happened.
struct Clock {
    at: u64,
    runs: bool,
}

/// What the pages do not know yet.
struct News {
    happened: Happened,
    /// The hand went on. That is told at once.
    hand: bool,
    /// Something else changed.
    other: bool,
    told_at: u64,
}

impl Table {
    /// Goes on with a session, or begins one. Nobody has a page open yet, so
    /// whoever sits is away.
    pub fn new(mut session: Session, settings: Settings, now: u64) -> Self {
        for person in &mut session.people {
            if let Some(place) = &mut person.place {
                place.away_since = Some(now);
            }
        }
        Self {
            session,
            settings,
            pages: BTreeMap::new(),
            playing: None,
            // So that no hand of an earlier run had the number of one of these:
            // a hand takes seconds, and the numbers count milliseconds.
            hand: now,
            turns: 0,
            next_hand: None,
            clock: Clock {
                at: now,
                runs: false,
            },
            news: News {
                happened: Happened::nothing(),
                hand: false,
                other: false,
                told_at: 0,
            },
            is_unsaved: false,
        }
    }

    /// From now on these count, and for a hand that runs those of before.
    pub fn set_settings(&mut self, settings: Settings, now: u64) {
        if settings == self.settings {
            return;
        }
        self.change(now, |table| {
            if let Some(growth_ms) = settings.growth_ms
                && settings.growth_ms != table.settings.growth_ms
            {
                // Of a longer time of before no more is over than one step.
                let level_ms = &mut table.session.level_ms;
                *level_ms = growth_ms.min(*level_ms);
            }
            table.settings = settings;
            table.news.other = true;
        });
    }

    /// Somebody opened a page.
    pub fn opened(&mut self, page: ViewId, member: MemberId, now: u64) {
        self.change(now, |table| {
            table.pages.insert(page, member);
            table.news.other = true;
            table.is_here(member);
        });
    }

    /// A page is closed. Who has no other one is away.
    pub fn closed(&mut self, page: ViewId, now: u64) {
        self.change(now, |table| {
            let Some(member) = table.pages.remove(&page) else {
                return;
            };
            table.news.other = true;
            if !table.pages.values().any(|other| *other == member) {
                table.goes_away(member, now);
            }
        });
    }

    /// Somebody pressed something. What they may not do, or pressed too late,
    /// does nothing but show that they are here.
    ///
    /// What was pressed for another hand or another number of chips is late when
    /// it brings chips or a seat, and for another turn when it is a turn: that
    /// says what a call costs too. To leave, or to be here, means the same
    /// whenever it comes.
    pub fn press(&mut self, member: MemberId, press: Press, now: u64) {
        self.change(now, |table| {
            table.is_here(member);
            let seen = table.turn();
            let is_this_hand = press.seen.hand == seen.hand;
            let is_as_shown = is_this_hand && press.stack == table.settings.stack;
            match press.act {
                Act::SitDown(seat) if is_as_shown => table.sit_down(member, seat),
                Act::BuyIn if is_as_shown => table.buy_in(member),
                Act::PlayAgain if is_as_shown => table.play_again(member),
                Act::Play(action) if press.seen == seen => table.act(member, action, now),
                Act::Leave => table.leave(member, now),
                Act::SitDown(_) | Act::BuyIn | Act::PlayAgain | Act::Play(_) | Act::Back => {}
            }
        });
    }

    /// Everything that happens to a table goes through here: the time is counted
    /// up to now, and afterwards it is looked at whether the next hand can come.
    fn change<T>(&mut self, now: u64, act: impl FnOnce(&mut Self) -> T) -> T {
        self.count_time(now);
        let done = act(self);
        self.plan(now);
        done
    }

    /// The session, when it is another than the one that was kept.
    pub fn take_unsaved(&mut self) -> Option<Session> {
        std::mem::take(&mut self.is_unsaved).then(|| self.session.to_keep())
    }

    /// It could not be kept: the next time then.
    pub fn is_not_saved(&mut self) {
        self.is_unsaved = true;
    }

    /// The session as it is.
    #[cfg(test)]
    pub fn session(&self) -> &Session {
        &self.session
    }
}
