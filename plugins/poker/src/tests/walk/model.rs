//! Who sits where with how much, written down in the plainest way: a list for
//! each thing one can be, and no clock but the moments it is told.

use std::collections::{BTreeMap, BTreeSet};

use parties_plugin::MemberId;
use parties_plugin::text::Timed;
use poker_rules::SEATS;

use super::super::support::Game;
use crate::server::{MAX_PRESSES, PRESSES_MS};
use crate::session::Session;
use crate::settings::LAST_LEVEL;
use crate::table::SEAT_KEPT_MS;
use crate::talk::{Act, Next, Press, State};

pub struct Model {
    pub stack: u64,
    pub buy_in_again: bool,
    /// By the number of the seat.
    seats: BTreeMap<u8, MemberId>,
    /// Everybody who ever sat: what they have from before the hand that runs.
    chips: BTreeMap<MemberId, u64>,
    /// What they had when a new game began.
    aside: BTreeMap<MemberId, u64>,
    bought_in: BTreeMap<MemberId, u64>,
    buy_ins: BTreeMap<MemberId, u32>,
    /// Who bought in since this game began, and who played no hand since.
    in_the_game: BTreeSet<MemberId>,
    unplayed: BTreeSet<MemberId>,
    /// How long somebody sat there without chips while others could play.
    out: BTreeMap<MemberId, u64>,
    pub growth_ms: Option<u64>,
    level: u32,
    level_ms: u64,
    away: BTreeMap<MemberId, u64>,
    missed: BTreeMap<MemberId, u32>,
    leaves: BTreeSet<MemberId>,
    /// Those who could play when it was looked at last, from the seat 0 on.
    pub could_play: Vec<MemberId>,
    pressed: BTreeMap<MemberId, (u64, u32)>,
    now: u64,
}

impl Model {
    pub fn new(stack: u64, buy_in_again: bool, game: &Game) -> Self {
        Self {
            stack,
            buy_in_again,
            seats: BTreeMap::new(),
            chips: BTreeMap::new(),
            aside: BTreeMap::new(),
            bought_in: BTreeMap::new(),
            buy_ins: BTreeMap::new(),
            in_the_game: BTreeSet::new(),
            unplayed: BTreeSet::new(),
            out: BTreeMap::new(),
            growth_ms: None,
            level: 0,
            level_ms: 0,
            away: BTreeMap::new(),
            missed: BTreeMap::new(),
            leaves: BTreeSet::new(),
            could_play: Vec::new(),
            pressed: BTreeMap::new(),
            now: game.now(),
        }
    }

    fn sits(&self, member: MemberId) -> bool {
        self.seats.values().any(|one| *one == member)
    }

    fn gets_up(&mut self, member: MemberId) {
        self.seats.retain(|_, one| *one != member);
        self.away.remove(&member);
        self.missed.remove(&member);
        self.leaves.remove(&member);
        self.out.remove(&member);
    }

    fn buys_in(&mut self, member: MemberId) {
        *self.chips.entry(member).or_default() += self.stack;
        *self.bought_in.entry(member).or_default() += self.stack;
        *self.buy_ins.entry(member).or_default() += 1;
        self.in_the_game.insert(member);
        self.unplayed.insert(member);
        self.out.remove(&member);
    }

    fn is_here(&mut self, member: MemberId) {
        self.away.remove(&member);
    }

    pub fn can_play(&self) -> Vec<MemberId> {
        let sitting = self.seats.values().copied();
        let can = sitting.filter(|one| {
            self.chips[one] > 0 && !self.away.contains_key(one) && !self.leaves.contains(one)
        });
        can.collect()
    }

    pub fn chips_of(&self, members: &[MemberId]) -> u64 {
        members.iter().map(|member| self.chips[member]).sum()
    }

    pub fn opens(&mut self, member: MemberId) {
        self.is_here(member);
    }

    /// One page less, and so many are left.
    pub fn closes(&mut self, member: MemberId, pages: usize) {
        if pages == 0 && self.sits(member) {
            self.away.entry(member).or_insert(self.now);
        }
    }

    /// Whether the server part listens to one more press of theirs.
    pub fn is_heard(&mut self, member: MemberId) -> bool {
        let lately = self.pressed.entry(member).or_insert((self.now, 0));
        if self.now >= lately.0 + PRESSES_MS {
            *lately = (self.now, 0);
        }
        lately.1 += 1;
        lately.1 <= MAX_PRESSES
    }

    pub fn presses(
        &mut self,
        member: MemberId,
        press: Press,
        before: &State,
        did_act: bool,
    ) -> bool {
        if !self.is_heard(member) {
            return false;
        }
        self.is_here(member);
        let is_as_shown = press.seen.hand == before.turn.hand && press.stack == self.stack;
        let is_next = before.hand.as_ref().and_then(|hand| hand.next()) == Some(member);
        match press.act {
            Act::SitDown(seat) if is_as_shown => {
                let is_free = !self.seats.contains_key(&seat.number());
                let chips = self.chips.get(&member).copied().unwrap_or(0);
                let is_first = !self.in_the_game.contains(&member);
                let gets_some = chips == 0 && (is_first || self.buy_in_again);
                let has_room = !is_played(before) && before.seats.len() + 1 < SEATS;
                let may_sit = chips > 0 || gets_some || has_room;
                if is_free && !self.sits(member) && may_sit {
                    self.chips.entry(member).or_insert(0);
                    if gets_some {
                        self.buys_in(member);
                    }
                    self.seats.insert(seat.number(), member);
                }
            }
            Act::Leave if self.sits(member) => self.wants_to_leave(member, before),
            Act::BuyIn if is_as_shown => {
                if self.sits(member) && self.chips[&member] == 0 && self.buy_in_again {
                    self.buys_in(member);
                }
            }
            Act::PlayAgain if is_as_shown && self.sits(member) && !runs(before) => {
                let sitting: Vec<_> = self.seats.values().copied().collect();
                let rich = sitting.iter().filter(|one| self.chips[one] > 0).count();
                if !self.buy_in_again && sitting.len() >= 2 && rich <= 1 {
                    self.begins_anew(&sitting);
                }
            }
            Act::Play(_) if is_next && did_act => {
                self.missed.remove(&member);
            }
            _ => {}
        }
        true
    }

    fn begins_anew(&mut self, sitting: &[MemberId]) {
        let everybody: Vec<_> = self.chips.keys().copied().collect();
        for one in everybody {
            if self.unplayed.contains(&one) && self.chips[&one] == self.stack {
                continue;
            }
            let had = self.chips.insert(one, 0).unwrap_or(0);
            *self.aside.entry(one).or_default() += had;
            self.in_the_game.remove(&one);
            if sitting.contains(&one) {
                self.buys_in(one);
            }
        }
        (self.level, self.level_ms) = (0, 0);
    }

    /// The owner set another time. What of a longer one is over is one step.
    pub fn grows_every(&mut self, growth_ms: Option<u64>) {
        if let Some(growth_ms) = growth_ms.filter(|_| growth_ms != self.growth_ms) {
            self.level_ms = self.level_ms.min(growth_ms);
        }
        self.growth_ms = growth_ms;
    }

    fn wants_to_leave(&mut self, member: MemberId, before: &State) {
        if runs(before) && before.players().contains(&member) {
            self.leaves.insert(member);
        } else {
            self.gets_up(member);
        }
    }

    /// Time passed up to a moment in which something may have happened. Says
    /// whether somebody let their turn pass.
    pub fn time_is(&mut self, now: u64, before: &State) -> bool {
        if is_played(before) {
            self.level_ms += now - self.now;
        }
        if is_played(before) || is_full(before) {
            let sitting = self.seats.values();
            for out in sitting.filter(|member| self.chips[*member] == 0) {
                *self.out.entry(*out).or_default() += now - self.now;
            }
        }
        self.now = now;
        self.could_play = self.can_play();
        let hand = before.hand.as_ref().filter(|_| runs(before));
        let late = hand.filter(|hand| hand.time.end_ms <= now);
        if let Some(late) = late.and_then(|hand| hand.next()) {
            let missed = self.missed.entry(late).or_default();
            *missed += 1;
            if *missed >= 2 {
                self.away.entry(late).or_insert(now);
            }
        }
        let gone: Vec<_> = self
            .away
            .iter()
            .filter(|(member, since)| {
                now >= **since + SEAT_KEPT_MS && !self.leaves.contains(*member)
            })
            .map(|(member, _)| *member)
            .chain(
                self.out
                    .iter()
                    .filter(|(_, ms)| **ms >= SEAT_KEPT_MS)
                    .map(|(member, _)| *member),
            )
            .collect();
        for member in gone {
            self.wants_to_leave(member, before);
        }
        late.is_some()
    }

    /// When a hand ended, everybody has what its end left them with. Blinds that
    /// take all somebody has can end it with its start.
    pub fn hand_went_on(&mut self, before: &State, after: &State) {
        let is_new = before.turn.hand != after.turn.hand;
        if is_new {
            self.blinds_grow();
        }
        if after.is_over() && (runs(before) || is_new) {
            let hand = after.hand.as_ref().expect("its end");
            let came_with = self.chips_of(&after.players());
            for player in &hand.players {
                self.unplayed.remove(&player.member);
                let seats = &hand.seen.table.seats;
                let seat = seats.iter().find(|one| one.seat == player.seat);
                self.chips
                    .insert(player.member, seat.expect("they played").stack);
            }
            assert_eq!(self.chips_of(&after.players()), came_with);
            for member in std::mem::take(&mut self.leaves) {
                self.gets_up(member);
            }
        }
    }

    /// One step for a hand, and what was played beyond counts for the next.
    fn blinds_grow(&mut self) {
        match self.growth_ms {
            None => (self.level, self.level_ms) = (0, 0),
            Some(growth_ms) if self.level_ms >= growth_ms && self.level < LAST_LEVEL => {
                self.level += 1;
                self.level_ms %= growth_ms;
            }
            Some(_) => {}
        }
    }

    /// The server starts anew: a hand that ran never was. How long the blinds
    /// were played is known up to when it was kept last.
    pub fn restarts(&mut self, now: u64, is_broken: bool, kept: &Session) {
        self.out.clear();
        (self.level, self.level_ms) = (kept.level, kept.level_ms);
        for member in std::mem::take(&mut self.leaves) {
            self.gets_up(member);
        }
        if is_broken {
            let (stack, buy_in_again) = (self.stack, self.buy_in_again);
            self.seats.clear();
            self.chips.clear();
            self.aside.clear();
            self.bought_in.clear();
            self.buy_ins.clear();
            self.in_the_game.clear();
            self.unplayed.clear();
            (self.stack, self.buy_in_again) = (stack, buy_in_again);
        }
        self.missed.clear();
        self.pressed.clear();
        self.now = now;
        self.away = self.seats.values().map(|member| (*member, now)).collect();
    }

    pub fn agrees(&self, state: &State) {
        let seats: BTreeMap<_, _> = state
            .seats
            .iter()
            .map(|one| (one.seat.number(), one.member))
            .collect();
        assert_eq!(seats, self.seats);
        for one in &state.seats {
            let since = one.away.map(|away| away.kept.start_ms);
            assert_eq!(since, self.away.get(&one.member).copied(), "{one:?}");
            assert_eq!(one.leaves, self.leaves.contains(&one.member), "{one:?}");
            if !(runs(state) && state.players().contains(&one.member)) {
                assert_eq!(one.chips, self.chips[&one.member], "{one:?}");
            }
        }
        for one in &state.seats {
            let is_out = self.chips[&one.member] == 0;
            assert_eq!(one.out.is_some(), is_out, "{one:?}");
            let Some(out) = one.out else { continue };
            let sat = self.out.get(&one.member).copied().unwrap_or(0);
            assert_eq!(
                out.end_ms - self.now_of(&out),
                SEAT_KEPT_MS - sat,
                "{one:?}"
            );
            assert_eq!(
                out.paused_at_ms.is_none(),
                is_played(state) || is_full(state)
            );
        }
        for one in &state.session.people {
            assert_eq!(one.bought_in, self.bought_in[&one.member]);
            assert_eq!(one.buy_ins, self.buy_ins[&one.member]);
        }
        self.agrees_on_the_blinds(state);
        let balances: BTreeMap<_, _> = state
            .session
            .people
            .iter()
            .map(|one| (one.member, one.chips))
            .collect();
        let chips = self.chips.iter().map(|(member, chips)| {
            let aside = self.aside.get(member).copied().unwrap_or(0);
            (
                *member,
                (chips + aside) as i64 - self.bought_in[member] as i64,
            )
        });
        assert_eq!(balances, chips.collect());
    }

    /// In a hand the moment of the next blinds is where this clock says. Between
    /// two hands the walk compares what was told with the hand that comes.
    fn agrees_on_the_blinds(&self, state: &State) {
        let Some(growth_ms) = self.growth_ms else {
            return assert_eq!(state.terms.growth, None);
        };
        if !runs(state) {
            return;
        }
        assert_eq!(state.terms.growth.is_some(), self.level < LAST_LEVEL);
        if let Some(growth) = &state.terms.growth {
            assert_eq!(growth.time.paused_at_ms, None);
            assert_eq!(growth.time.end_ms, self.now + growth_ms - self.level_ms);
        }
    }

    /// For a time that stands still, the moment at which it does.
    fn now_of(&self, time: &Timed) -> u64 {
        time.paused_at_ms.unwrap_or(self.now)
    }
}

fn is_full(state: &State) -> bool {
    state.seats.len() == SEATS
}

/// A hand runs or is about to start.
fn is_played(state: &State) -> bool {
    matches!(state.next, Next::Turn | Next::Hand(_))
}

fn runs(state: &State) -> bool {
    state.hand.is_some() && !state.is_over()
}
