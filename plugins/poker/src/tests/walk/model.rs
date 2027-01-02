//! Who sits where with how much, written down in the plainest way: a list for
//! each thing one can be, and no clock but the moments it is told.

use std::collections::{BTreeMap, BTreeSet};

use parties_plugin::MemberId;

use super::super::support::Game;
use crate::server::{MAX_PRESSES, PRESSES_MS};
use crate::table::SEAT_KEPT_MS;
use crate::talk::{Act, Press, State};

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
    }

    fn buys_in(&mut self, member: MemberId) {
        *self.chips.entry(member).or_default() += self.stack;
        *self.bought_in.entry(member).or_default() += self.stack;
    }

    fn is_here(&mut self, member: MemberId) {
        self.away.remove(&member);
        self.missed.remove(&member);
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

    pub fn presses(&mut self, member: MemberId, press: Press, before: &State) -> bool {
        if !self.is_heard(member) {
            return false;
        }
        self.is_here(member);
        let is_as_shown = press.seen.hand == before.turn.hand && press.stack == self.stack;
        match press.act {
            Act::SitDown(seat) if is_as_shown => {
                let is_free = !self.seats.contains_key(&seat.number());
                if is_free && !self.sits(member) {
                    let is_new = !self.chips.contains_key(&member);
                    self.chips.entry(member).or_insert(0);
                    if is_new || (self.chips[&member] == 0 && self.buy_in_again) {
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
                    for one in sitting {
                        let had = self.chips.insert(one, 0).unwrap_or(0);
                        *self.aside.entry(one).or_default() += had;
                        self.buys_in(one);
                    }
                }
            }
            _ => {}
        }
        true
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
        if after.is_over() && (runs(before) || is_new) {
            let hand = after.hand.as_ref().expect("its end");
            let came_with = self.chips_of(&after.players());
            for player in &hand.players {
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

    /// The server starts anew: a hand that ran never was.
    pub fn restarts(&mut self, now: u64, is_broken: bool) {
        for member in std::mem::take(&mut self.leaves) {
            self.gets_up(member);
        }
        if is_broken {
            let (stack, buy_in_again) = (self.stack, self.buy_in_again);
            self.seats.clear();
            self.chips.clear();
            self.aside.clear();
            self.bought_in.clear();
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
}

fn runs(state: &State) -> bool {
    state.hand.is_some() && !state.is_over()
}
