//! Whole sessions of random people, and what holds after every step of each.
//!
//! Beside the table a plain model of who may sit where with how much
//! ([`Model`]) is told the same, and both have to agree all the time. What the
//! model knows of a hand is what a watcher sees.

mod model;

use std::collections::BTreeMap;

use parties_plugin::server::Value;
use parties_plugin::{MemberId, ViewId};
use poker_rules::{Action, Raise, SEATS, Stage};

use super::pages::Reader;
use super::support::{Game, Random, choice, deal_next, in_the_hand, number, seat};
use super::telling::Follower;
use crate::table::{SEAT_KEPT_MS, TELL_EACH_MS};
use crate::talk::{Act, Next, Press, Sitting, State, Turn};
use model::Model;

const SESSIONS: u64 = if cfg!(debug_assertions) { 22 } else { 1_000 };
const STEPS: u64 = if cfg!(debug_assertions) { 250 } else { 600 };

/// How often something happened in all sessions.
#[derive(Debug, Default)]
struct Seen {
    hands: u32,
    full_tables: u32,
    full_and_idle: u32,
    refused: u32,
    timeouts: u32,
    lost_seats: u32,
    out_too_long: u32,
    blinds_grew: u32,
    bought_in: u32,
    played_again: u32,
    restarts: u32,
    broken: u32,
}

struct Walk {
    game: Game,
    model: Model,
    random: Random,
    followers: BTreeMap<ViewId, Follower>,
    /// One of the pages, as somebody has it open.
    reader: Option<Reader>,
    /// The turns of before, for presses that come too late.
    old: Vec<Turn>,
    people: u64,
    /// The file as it was broken last.
    broken: Vec<u8>,
    /// The big blind of the last hand.
    big: u64,
    seen: Seen,
}

#[test]
fn whatever_everybody_does_the_game_goes_on_and_the_chips_add_up() {
    let mut seen = Seen::default();
    for seed in 0..SESSIONS {
        let mut walk = Walk::new(seed, seen);
        for _ in 0..STEPS {
            walk.step();
            walk.holds();
        }
        walk.comes_to_rest();
        seen = walk.seen;
    }
    println!("{seen:?} in {SESSIONS} sessions of {STEPS} steps");
    let Seen {
        hands,
        full_tables,
        full_and_idle,
        refused,
        timeouts,
        lost_seats,
        out_too_long,
        blinds_grew,
        bought_in,
        played_again,
        restarts,
        broken,
    } = seen;
    assert!(u64::from(hands) > 5 * SESSIONS);
    let others = [
        full_tables,
        full_and_idle,
        refused,
        timeouts,
        lost_seats,
        out_too_long,
        blinds_grew,
        bought_in,
        played_again,
        restarts,
        broken,
    ];
    assert!(others.iter().all(|times| *times > 0), "{others:?}");
}

impl Walk {
    fn new(seed: u64, seen: Seen) -> Self {
        let mut random = Random(seed);
        deal_next([], !seed);
        // From two who play to nine and some who watch.
        let people = random.between(2, 13);
        let again = !random.once_in(3);
        let settings = [
            // Short stacks are lost sooner.
            ("stack", number(200)),
            ("blinds", choice("20")),
            ("buy-in-again", Value::Toggle(again)),
            ("time-to-act", number(random.between(10, 40))),
            ("blinds-grow", choice("10")),
        ];
        let mut game = Game::with(&settings);
        game.open(people);
        let mut model = Model::new(200, again, &game);
        model.grows_every(Some(600_000));
        let mut walk = Self {
            game,
            model,
            random,
            followers: BTreeMap::new(),
            reader: None,
            old: Vec::new(),
            people,
            broken: Vec::new(),
            big: u64::MAX,
            seen,
        };
        walk.model.opens(people);
        // Some begin where one has won all there is, and nobody does anything.
        if seed.is_multiple_of(11) {
            walk.one_wins_everything();
            return walk;
        }
        for member in 1..=people {
            walk.opens(member);
            if !walk.random.once_in(5) {
                walk.presses(member, Act::SitDown(seat((member % SEATS as u64) as u8)));
            }
        }
        walk
    }

    /// Nine sit down, and all bet everything until one has it.
    fn one_wins_everything(&mut self) {
        self.people = self.people.max(SEATS as u64);
        for member in 1..=SEATS as u64 {
            self.opens(member);
            self.means(member, Act::SitDown(seat(member as u8 - 1)));
        }
        while self.have_chips() > 1 {
            // So long that nobody presses too much, and short for a turn.
            self.passes(5_000);
            let stage = self.game.state().hand.map(|hand| hand.seen.table.stage);
            if let (Some(next), Some(Stage::Next(choices))) = (self.game.next(), stage) {
                let action = match choices.raise {
                    Raise::Between { most: to, .. } | Raise::AllIn { to } => Action::RaiseTo(to),
                    Raise::No => Action::Call,
                };
                self.means(next, Act::Play(action));
            }
        }
        while self.game.state().seats.len() == SEATS {
            self.passes(20_000);
            self.holds();
        }
        self.seen.full_and_idle += 1;
    }

    fn have_chips(&self) -> usize {
        let seats = self.game.state().seats.into_iter();
        seats.filter(|one| one.chips > 0).count()
    }

    /// Presses it on a page that shows how it is now.
    fn means(&mut self, member: MemberId, act: Act) {
        let State { turn, terms, .. } = self.game.state();
        let page = self.game.pages_of(member)[0];
        let (seen, stack) = (turn, terms.stack);
        self.presses_on(page, Press { seen, stack, act });
    }

    fn step(&mut self) {
        let member = self.random.between(1, self.people);
        match self.random.between(0, 99) {
            0..=54 => self.next_plays(),
            55..=69 => {
                let act = self.any_act();
                self.presses(member, act);
            }
            70..=74 => self.opens(member),
            75..=79 => {
                let pages = self.game.pages_of(member);
                if let Some(page) = self.random.one_of(&pages) {
                    self.closes(page);
                }
            }
            80..=94 => {
                let long = [500, 5_000, 40_000, 200_000][self.random.between(0, 3) as usize];
                let ms = self.random.between(1, long);
                self.passes(ms);
            }
            95 | 96 => self.sets_something(),
            97 => self.leaves_the_party(member),
            98 => self.restarts(),
            _ => self.says_nonsense(member),
        }
        let turn = self.game.state().turn;
        if self.old.last() != Some(&turn) {
            self.old.push(turn);
        }
    }

    fn next_plays(&mut self) {
        let state = self.game.state();
        let Some(Stage::Next(choices)) = state.hand.as_ref().map(|hand| &hand.seen.table.stage)
        else {
            return self.passes(3_000);
        };
        let next = self.game.next().expect("somebody is next");
        let usual = match choices.call {
            0 => Action::Check,
            _ => Action::Call,
        };
        let action = match (self.random.between(0, 9), choices.raise) {
            (0, _) => Action::Fold,
            (1, Raise::AllIn { to }) => Action::RaiseTo(to),
            (1, Raise::Between { most, .. }) => Action::RaiseTo(most),
            (
                2 | 3,
                Raise::Between {
                    least, half_pot, ..
                },
            ) => Action::RaiseTo(self.random.between(least, half_pot)),
            _ => usual,
        };
        if self.game.pages_of(next).is_empty() {
            return self.passes(7_000);
        }
        let is_heard = self.presses(next, Act::Play(action));
        let now = self.game.state().turn;
        assert!(!is_heard || now != state.turn, "{action:?} was allowed");
    }

    fn any_act(&mut self) -> Act {
        match self.random.between(0, 11) {
            0..=3 => Act::SitDown(seat(self.random.between(0, 8) as u8)),
            4 => Act::Leave,
            5 | 6 => Act::BuyIn,
            7 => Act::PlayAgain,
            8 => Act::Back,
            9 => Act::Play(Action::Fold),
            10 => Act::Play(Action::Check),
            _ => Act::Play(Action::RaiseTo(self.random.between(0, 5_000))),
        }
    }

    /// On one of their pages, mostly for what it shows. Says whether the press
    /// was counted at all.
    fn presses(&mut self, member: MemberId, act: Act) -> bool {
        let pages = self.game.pages_of(member);
        let Some(page) = self.random.one_of(&pages) else {
            return false;
        };
        let turn = self.game.state().turn;
        let late = self
            .random
            .once_in(8)
            .then(|| self.random.one_of(&self.old));
        let seen = match (act, late.flatten()) {
            // Whoever is next means this turn.
            (Act::Play(_), Some(_)) if self.game.next() == Some(member) => turn,
            (_, Some(old)) => old,
            _ => turn,
        };
        let now = self.game.state();
        let stack = match self.random.once_in(16) {
            true => 100 * self.random.between(0, 20),
            false => now.terms.stack,
        };
        self.presses_on(page, Press { seen, stack, act })
    }

    fn presses_on(&mut self, page: ViewId, press: Press) -> bool {
        let (member, act) = (self.game.pages[&page].member, press.act);
        let before = self.game.state();
        self.game.press_for(page, press);
        let did_act = self.game.state().turn != before.turn;
        let is_heard = self.model.presses(member, press, &before, did_act);
        let after = self.follows(&before);
        self.seen.refused += u32::from(after.seats == before.seats && after.turn == before.turn);
        self.seen.bought_in += u32::from(act == Act::BuyIn && after.session != before.session);
        self.seen.played_again +=
            u32::from(act == Act::PlayAgain && after.session != before.session);
        is_heard
    }

    fn opens(&mut self, member: MemberId) {
        let before = self.game.state();
        self.game.open(member);
        self.model.opens(member);
        self.follows(&before);
    }

    fn closes(&mut self, page: ViewId) {
        let before = self.game.state();
        let member = self.game.pages[&page].member;
        self.game.close_page(page);
        self.model.closes(member, self.game.pages_of(member).len());
        self.follows(&before);
    }

    /// From one moment to the next in which something happens by itself.
    fn passes(&mut self, ms: u64) {
        let end = self.game.now() + ms;
        loop {
            let room = self.game.server.part().room(self.game.activity);
            let next = room.expect("the table").table.next_moment();
            let moment = next.unwrap_or(end).clamp(self.game.now(), end);
            let before = self.game.state();
            self.game.pass(moment - self.game.now());
            let missed = self.model.time_is(moment, &before);
            self.seen.timeouts += u32::from(missed);
            let after = self.follows(&before);
            if before.turn.hand != after.turn.hand {
                self.seen.hands += 1;
                self.seen.full_tables += u32::from(after.players().len() == SEATS);
                // All who could play do, and for the blinds that were told.
                assert_eq!(after.players(), self.model.could_play);
                let table = &after.hand.as_ref().expect("it was dealt").seen.table;
                let told = before.terms.blinds;
                assert_eq!((table.small_blind, table.big_blind), (told.small, told.big));
                // Blinds that took all somebody had can have ended it at once,
                // and then the state is already about the hand after it.
                if !after.is_over() {
                    assert_eq!(after.terms, before.terms);
                }
                self.seen.blinds_grew += u32::from(told.big > self.big);
                self.big = told.big;
            }
            if before.seats.len() > after.seats.len() {
                self.seen.lost_seats += 1;
                let is_out = |one: &&Sitting| one.out.is_some() && one.away.is_none();
                let out = before.seats.iter().filter(is_out);
                let gone = out.filter(|one| after.seats.iter().all(|now| now.seat != one.seat));
                self.seen.out_too_long += gone.count() as u32;
            }
            if moment == end {
                return;
            }
        }
    }

    fn sets_something(&mut self) {
        let before = self.game.state();
        let (key, value) = match self.random.between(0, 4) {
            0 => {
                let again = self.random.once_in(2);
                self.model.buy_in_again = again;
                ("buy-in-again", Value::Toggle(again))
            }
            1 => {
                let stack = 100 * self.random.between(2, 20);
                self.model.stack = stack;
                ("stack", number(stack))
            }
            2 => ("time-to-act", number(self.random.between(10, 60))),
            3 => (
                "blinds",
                choice(["200", "100", "50", "20"][self.random.between(0, 3) as usize]),
            ),
            _ => {
                let minutes = [0, 10, 30][self.random.between(0, 2) as usize];
                let growth_ms = (minutes > 0).then_some(minutes * 60_000);
                self.model.grows_every(growth_ms);
                let minutes = match minutes {
                    0 => "off".to_owned(),
                    _ => minutes.to_string(),
                };
                ("blinds-grow", choice(&minutes))
            }
        };
        self.game.set(&[(key, value)]);
        self.follows(&before);
    }

    /// Out of the party: the server closes their pages, and nobody has a name
    /// for them any more.
    fn leaves_the_party(&mut self, member: MemberId) {
        self.game.server.party().leave(member);
        for page in self.game.pages_of(member) {
            self.closes(page);
        }
    }

    fn restarts(&mut self) {
        self.seen.restarts += 1;
        let is_broken = self.random.once_in(4) && self.game.kept().exists();
        if is_broken {
            self.seen.broken += 1;
            self.breaks_the_file();
        }
        let pages = std::mem::take(&mut self.game.pages);
        if is_broken || self.random.once_in(2) {
            self.game.server.fail();
        } else {
            self.game.server.restart();
        }
        self.followers.clear();
        let kept = self.game.session();
        self.model.restarts(self.game.now(), is_broken, &kept);
        // Most of them come back.
        for page in pages.into_values() {
            if !self.random.once_in(4) {
                self.opens(page.member);
            }
        }
        if self.game.pages.is_empty() {
            self.opens(self.people);
        }
    }

    /// One bit of it. What was broken before, and not written anew since, stays
    /// as it is: the same bit once more would mend it.
    fn breaks_the_file(&mut self) {
        let mut file = std::fs::read(self.game.kept()).expect("it is kept");
        if file == self.broken {
            return;
        }
        let at = self.random.between(0, file.len() as u64 - 1) as usize;
        file[at] ^= 1 << self.random.between(0, 7);
        std::fs::write(self.game.kept(), &file).expect("written");
        self.broken = file;
    }

    fn says_nonsense(&mut self, member: MemberId) {
        let Some(page) = self.game.pages_of(member).pop() else {
            return;
        };
        let bytes: Vec<u8> = (0..self.random.between(0, 30))
            .map(|_| self.random.next() as u8 | 0x80)
            .collect();
        let before = self.game.state();
        self.game.server.say_bytes(page, &bytes);
        self.model.is_heard(member);
        let after = self.game.state();
        assert_eq!((&after.seats, &after.hand), (&before.seats, &before.hand));
        for told in self.game.server.told(page) {
            assert_eq!(told.terms, before.terms);
        }
    }

    /// Every page reads what it was told, which is how it is now, and the model
    /// hears how the hand stands.
    fn follows(&mut self, before: &State) -> State {
        let after = self.game.state();
        let now = self.game.now();
        let pages = &self.game.pages;
        self.reader = self
            .reader
            .take()
            .filter(|one| pages.contains_key(&one.view));
        for (id, page) in &mut self.game.pages {
            // The first is the one it knew already.
            let known = usize::from(self.followers.contains_key(id));
            let follower = self.followers.entry(*id).or_default();
            let last = page.told.last().cloned();
            if self.reader.is_none() && self.random.once_in(4) {
                self.reader = Some(Reader::new(*id, page.member, &mut self.random));
            }
            if let Some(reader) = self.reader.as_mut().filter(|one| one.view == *id) {
                reader.reads(now, page.told.iter().skip(known));
            }
            for state in page.told.drain(..).skip(known) {
                follower.follow(&state);
                assert_eq!(state.terms, after.terms);
                assert_eq!(state.seats, after.seats);
                assert_eq!((&state.session, &state.next), (&after.session, &after.next));
            }
            page.told.extend(last);
        }
        self.model.hand_went_on(before, &after);
        self.model.agrees(&after);
        after
    }

    fn holds(&mut self) {
        let state = self.game.state();

        // No chip appears but by a buy-in, and what somebody wins another
        // loses.
        let people = &state.session.people;
        assert_eq!(people.iter().map(|one| one.chips).sum::<i64>(), 0);
        let now = self.game.now();
        if state.hand.is_some() && !state.is_over() {
            let came_with = self.model.chips_of(&state.players());
            assert_eq!(in_the_hand(&state), came_with);
        }

        // Somebody is next and has a time, or a time is set, or fewer than two
        // can play.
        match &state.next {
            Next::Turn => {
                let hand = state.hand.as_ref().expect("a hand");
                assert!(hand.next().is_some() && hand.time.end_ms > now);
            }
            Next::Hand(time) => assert!(time.end_ms > now && time.end_ms <= now + 30_000),
            Next::Players | Next::Game => assert!(self.model.can_play().len() < 2, "{state:?}"),
        }
        for one in &state.seats {
            // Nobody has a seat for ever who is not there.
            let is_there = !self.game.pages_of(one.member).is_empty();
            match one.away {
                Some(away) => {
                    assert_eq!(away.has_page, is_there);
                    let ends_by_itself =
                        away.kept.end_ms > now && away.kept.end_ms <= now + SEAT_KEPT_MS;
                    assert!(ends_by_itself || (one.leaves && state.next == Next::Turn));
                }
                None => assert!(is_there || one.leaves, "{one:?}"),
            }
            // Nor who is there and has nothing, as long as others play.
            if let Some(out) = one.out.filter(|out| out.paused_at_ms.is_none()) {
                assert!(out.end_ms > now && out.end_ms <= now + SEAT_KEPT_MS);
            }
        }
        let room = self.game.server.part().room(self.game.activity);
        let next = room.expect("the table").table.next_moment();
        let waits = state.next == Next::Players || state.next == Next::Game;
        let is_away = state.seats.iter().any(|one| one.away.is_some());
        // And somebody new finds a seat some day.
        let is_full = state.seats.len() == SEATS;
        assert!(next.is_some_and(|next| next > now) || (waits && !is_away && !is_full));
    }

    /// Everybody goes. The last hand comes to its end, and nobody sits there
    /// any more; whoever comes then can play.
    fn comes_to_rest(&mut self) {
        for page in self.game.pages.keys().copied().collect::<Vec<_>>() {
            self.closes(page);
        }
        self.passes(SEAT_KEPT_MS);
        // The longest hand there can be from here on: nobody raises any more.
        while self.game.state().hand.is_some() {
            self.passes(60_000);
        }
        assert!(self.game.state().seats.is_empty());
        for member in [500, 501] {
            self.opens(member);
            self.means(member, Act::SitDown(seat(member as u8 - 244)));
        }
        self.holds();
        let before = self.game.state().turn;
        self.passes(10_000);
        // It can be over already: by then the blinds may take all they have.
        assert!(self.game.state().turn.hand != before.hand);
        // Every page knows it.
        self.passes(TELL_EACH_MS);
        for page in self.game.pages.values() {
            let told = page.last();
            let now = self.game.state_of(page.member);
            assert_eq!(
                (&told.seats, &told.session, &told.you),
                (&now.seats, &now.session, &now.you)
            );
        }
    }
}
