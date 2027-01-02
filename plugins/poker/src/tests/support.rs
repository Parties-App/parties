//! A table in a test, and everybody who has its page open.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

use parties_plugin::server::Value;
use parties_plugin::testing::{TestParty, TestServer};
use parties_plugin::{ActivityId, MemberId, ViewId};
use poker_rules::{Action, BadRandomness, Card, Deck, Event, Raise, Rank, Seat, Stage, Suit};

use crate::server::{Dealer, PRESSES_MS, Server, name};
use crate::session::Session;
use crate::table::PAUSE_MS;
use crate::talk::{Act, Next, Press, Sitting, State, Turn};

pub type Poker = TestServer<Server<Stacked>>;

/// SplitMix64: the same numbers from the same seed.
#[derive(Clone)]
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// From `from` to `to`, both included. Good enough for a test.
    pub fn between(&mut self, from: u64, to: u64) -> u64 {
        from + self.next() % (to - from + 1)
    }

    /// Once in so many times.
    pub fn once_in(&mut self, times: u64) -> bool {
        self.next().is_multiple_of(times)
    }

    pub fn one_of<T: Copy>(&mut self, things: &[T]) -> Option<T> {
        let last = things.len().checked_sub(1)?;
        Some(things[self.between(0, last as u64) as usize])
    }

    pub fn shuffle<T>(&mut self, things: &mut [T]) {
        for last in (1..things.len()).rev() {
            things.swap(last, self.between(0, last as u64) as usize);
        }
    }

    pub fn cards(&mut self) -> [Card; 52] {
        let mut cards = Card::ALL;
        self.shuffle(&mut cards);
        cards
    }
}

thread_local! {
    /// The decks of the next hands. Without one the cards come from `CHANCE`.
    static NEXT: RefCell<VecDeque<[Card; 52]>> = const { RefCell::new(VecDeque::new()) };
    /// All decks that were dealt.
    static DEALT: RefCell<Vec<[Card; 52]>> = const { RefCell::new(Vec::new()) };
    static CHANCE: RefCell<Random> = const { RefCell::new(Random(1)) };
}

/// Deals what a test wants.
#[derive(Default)]
pub struct Stacked;

impl Dealer for Stacked {
    fn deck(&mut self, _: &mut dyn FnMut(&mut [u8])) -> Result<Deck, BadRandomness> {
        let next = NEXT.with_borrow_mut(VecDeque::pop_front);
        let cards = next.unwrap_or_else(|| CHANCE.with_borrow_mut(Random::cards));
        DEALT.with_borrow_mut(|dealt| dealt.push(cards));
        Ok(Deck::in_order(cards).expect("every card once"))
    }
}

/// The next hands have these decks, and those after them come from the seed.
pub fn deal_next(decks: impl IntoIterator<Item = [Card; 52]>, seed: u64) {
    NEXT.with_borrow_mut(|next| {
        next.clear();
        next.extend(decks);
    });
    DEALT.with_borrow_mut(Vec::clear);
    CHANCE.set(Random(seed));
}

/// The decks of all hands since.
pub fn dealt() -> Vec<[Card; 52]> {
    DEALT.with_borrow(Vec::clone)
}

pub fn seat(number: u8) -> Seat {
    Seat::new(number).expect("a seat")
}

/// The deck that deals these cards to the players, from the left of the dealer,
/// and then the board: "Qh" is the queen of hearts.
pub fn deck(own: &[&str], board: &str) -> [Card; 52] {
    let card = |name: &str| {
        let (rank, suit) = name.split_at(1);
        Card {
            rank: Rank::ALL["23456789TJQKA".find(rank).expect("a rank")],
            suit: Suit::ALL["cdhs".find(suit).expect("a suit")],
        }
    };
    let cards = |names: &str| -> Vec<Card> { names.split_whitespace().map(card).collect() };
    let own: Vec<_> = own.iter().map(|names| cards(names)).collect();
    let mut order: Vec<_> = own.iter().map(|two| two[0]).collect();
    order.extend(own.iter().map(|two| two[1]));
    order.extend(cards(board));
    let rest = Card::ALL.into_iter().filter(|card| !order.contains(card));
    let rest: Vec<_> = rest.collect();
    order.extend(rest);
    order.try_into().expect("52 cards")
}

/// A page and what it was told.
pub struct Page {
    pub member: MemberId,
    pub told: Vec<State>,
}

impl Page {
    pub fn last(&self) -> &State {
        self.told.last().expect("it was told something")
    }
}

/// One table, by way of the whole server part.
pub struct Game {
    pub server: Poker,
    pub activity: ActivityId,
    pub pages: BTreeMap<ViewId, Page>,
}

impl Game {
    /// With the defaults of the settings but for these.
    pub fn with(settings: &[(&str, Value)]) -> Self {
        let mut party = TestParty::new();
        for (key, value) in settings {
            party = party.setting(key, value.clone());
        }
        let mut server = Poker::new(party);
        let activity = server.start_activity(1, 1).expect("an activity");
        Self {
            server,
            activity,
            pages: BTreeMap::new(),
        }
    }

    pub fn new() -> Self {
        Self::with(&[])
    }

    /// The members from 1 on sit down at the seats from 0 on.
    pub fn of(players: u64, settings: &[(&str, Value)]) -> Self {
        let mut game = Self::with(settings);
        for member in 1..=players {
            game.sit(member, member as u8 - 1);
        }
        game
    }

    /// The same, and the first hand is dealt: by the seat 0.
    pub fn dealt(players: u64, settings: &[(&str, Value)]) -> Self {
        let mut game = Self::of(players, settings);
        game.pass(PAUSE_MS);
        assert!(game.runs());
        game
    }

    /// Changes settings of a table that is there.
    pub fn set(&mut self, settings: &[(&str, Value)]) {
        for (key, value) in settings {
            let party = self.server.party().clone();
            let _ = party.setting(key, value.clone());
        }
        self.server.configure();
        self.listen();
    }

    /// Every page reads what it was told.
    fn listen(&mut self) {
        for (id, page) in &mut self.pages {
            page.told.extend(self.server.told(*id));
        }
        let session = self.session();
        assert!(session.is_sound(), "{session:?}");
    }

    pub fn open(&mut self, member: MemberId) -> ViewId {
        let id = self.server.open(self.activity, member);
        let told = Vec::new();
        self.pages.insert(id, Page { member, told });
        self.listen();
        id
    }

    /// Closes all pages of a member.
    pub fn close(&mut self, member: MemberId) {
        for page in self.pages_of(member) {
            self.close_page(page);
        }
    }

    pub fn close_page(&mut self, page: ViewId) {
        self.pages.remove(&page);
        self.server.close(page);
        self.listen();
    }

    pub fn pages_of(&self, member: MemberId) -> Vec<ViewId> {
        let pages = self.pages.iter();
        let of_them = pages.filter(|(_, page)| page.member == member);
        of_them.map(|(id, _)| *id).collect()
    }

    /// The page a member opened last.
    pub fn page(&self, member: MemberId) -> &Page {
        let id = self.pages_of(member).pop().expect("an open page");
        &self.pages[&id]
    }

    pub fn press_at(&mut self, page: ViewId, seen: Turn, act: Act) {
        let stack = self.state().terms.stack;
        self.press_for(page, Press { seen, stack, act });
    }

    pub fn press_for(&mut self, page: ViewId, press: Press) {
        self.server.say(page, &press);
        self.listen();
    }

    /// As [`Self::pass`], but stops at every moment in which something happens
    /// by itself, and has `look` see what came of it.
    pub fn pass_and_look(&mut self, ms: u64, mut look: impl FnMut(&mut Self)) {
        let end = self.now() + ms;
        while self.now() < end {
            let room = self.server.part().room(self.activity);
            let next = room.expect("the table").table.next_moment();
            let moment = next.unwrap_or(end).clamp(self.now() + 1, end);
            self.pass(moment - self.now());
            look(self);
        }
    }

    /// Presses something on the last page of a member, for what it shows.
    pub fn press(&mut self, member: MemberId, act: Act) {
        let page = self.pages_of(member).pop().expect("an open page");
        let seen = self.pages[&page].last().turn;
        self.press_at(page, seen, act);
    }

    pub fn sit(&mut self, member: MemberId, number: u8) {
        if self.pages_of(member).is_empty() {
            self.open(member);
        }
        self.press(member, Act::SitDown(seat(number)));
    }

    /// Whoever is next does this.
    pub fn play(&mut self, action: Action) {
        let next = self.next().expect("somebody is next");
        self.press(next, Act::Play(action));
    }

    pub fn call(&mut self) {
        self.play(Action::Call);
    }

    pub fn check(&mut self) {
        self.play(Action::Check);
    }

    pub fn fold(&mut self) {
        self.play(Action::Fold);
    }

    pub fn raise(&mut self, to: u64) {
        self.play(Action::RaiseTo(to));
    }

    /// Everybody but the last folds.
    pub fn all_fold(&mut self) {
        while self.runs() {
            self.fold();
        }
    }

    /// Everybody bets all they have in this hand or the next, or calls it.
    pub fn all_in(&mut self) {
        if !self.runs() {
            self.next_hand();
        }
        while let Some(Stage::Next(choices)) = self.state().hand.map(|hand| hand.seen.table.stage) {
            self.play(match choices.raise {
                Raise::Between { most: to, .. } | Raise::AllIn { to } => Action::RaiseTo(to),
                Raise::No => Action::Call,
            });
        }
    }

    pub fn pass(&mut self, ms: u64) {
        self.server.pass(ms);
        self.listen();
    }

    pub fn now(&self) -> u64 {
        self.server.party().now()
    }

    /// Until the next hand is dealt.
    pub fn next_hand(&mut self) {
        let Next::Hand(time) = self.state().next else {
            panic!("no hand is about to start");
        };
        self.pass(time.end_ms - self.now());
        assert!(self.runs());
    }

    /// The server stops and starts again, or is killed and does. Everybody
    /// opens their pages again.
    pub fn restart(&mut self, killed: bool) {
        if killed {
            self.server.fail();
        } else {
            self.server.restart();
        }
        let pages = std::mem::take(&mut self.pages);
        for page in pages.into_values() {
            self.open(page.member);
        }
    }

    /// What somebody is told who knows nothing: as it is at this moment.
    pub fn state_of(&self, member: MemberId) -> State {
        let room = self.server.part().room(self.activity).expect("the table");
        room.table.telling().to(member)
    }

    /// As a stranger sees it.
    pub fn state(&self) -> State {
        self.state_of(u64::MAX)
    }

    pub fn session(&self) -> Session {
        let room = self.server.part().room(self.activity).expect("the table");
        room.table.session().clone()
    }

    pub fn kept(&self) -> std::path::PathBuf {
        self.server.party().folder().join(name(self.activity))
    }

    pub fn line(&self) -> String {
        let line = self.server.party().status(self.activity);
        line.expect("a line under the channel")
    }

    pub fn runs(&self) -> bool {
        self.next().is_some()
    }

    pub fn next(&self) -> Option<MemberId> {
        self.state().hand.and_then(|hand| hand.next())
    }

    pub fn sitting(&self, member: MemberId) -> Option<Sitting> {
        let mut seats = self.state().seats.into_iter();
        seats.find(|sitting| sitting.member == member)
    }

    pub fn chips(&self, member: MemberId) -> u64 {
        self.sitting(member).expect("they sit").chips
    }

    pub fn balance(&self, member: MemberId) -> i64 {
        let people = self.state().session.people;
        let of_them = people.iter().find(|balance| balance.member == member);
        of_them.expect("they sat down once").chips
    }

    /// What the last page of a member was told of the hand, one message after
    /// the other.
    pub fn events(&self, member: MemberId) -> Vec<Event> {
        let hands = self.page(member).told.iter();
        let hands = hands.filter_map(|state| state.hand.as_ref());
        hands.flat_map(|hand| hand.seen.events.clone()).collect()
    }

    /// So long that nobody counts what was pressed up to now.
    pub fn rest(&mut self) {
        self.pass(PRESSES_MS);
    }
}

impl State {
    pub fn players(&self) -> Vec<MemberId> {
        let players = self.hand.iter().flat_map(|hand| &hand.players);
        players.map(|player| player.member).collect()
    }

    pub fn is_over(&self) -> bool {
        let hand = self.hand.as_ref();
        hand.is_some_and(|hand| matches!(hand.seen.table.stage, Stage::Over(_)))
    }
}

pub fn number(value: u64) -> Value {
    Value::Number(value as f64)
}

pub fn choice(value: &str) -> Value {
    Value::Choice(value.to_owned())
}

/// Chips in what somebody is told of a hand that runs: behind and in front of
/// the seats, and in the pots.
pub fn in_the_hand(state: &State) -> u64 {
    let table = &state.hand.as_ref().expect("a hand").seen.table;
    let seats = table.seats.iter().map(|seat| seat.stack + seat.bet);
    let pots = table.pots.iter().map(|pot| pot.chips);
    seats.chain(pots).sum()
}
