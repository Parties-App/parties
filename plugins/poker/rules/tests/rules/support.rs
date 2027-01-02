//! Hands with known cards, random numbers that are the same each time, and what
//! a hand is worth, reckoned the plain way.

use poker_rules::{
    ActError, Action, Card, Deck, Event, Hand, Happened, Raise, Rank, Seat, Setup, Stage, Suit,
    Table, Viewer,
};

pub fn seat(number: u8) -> Seat {
    Seat::new(number).unwrap()
}

/// "Qh" is the queen of hearts, "Tc" the ten of clubs.
pub fn card(name: &str) -> Card {
    let mut letters = name.chars();
    let rank = "23456789TJQKA".find(letters.next().unwrap()).unwrap();
    let suit = "cdhs".find(letters.next().unwrap()).unwrap();
    Card {
        rank: Rank::ALL[rank],
        suit: Suit::ALL[suit],
    }
}

pub fn cards<const N: usize>(names: &str) -> [Card; N] {
    let all: Vec<_> = names.split_whitespace().map(card).collect();
    all.try_into().unwrap()
}

/// The stacks of the seats from 0 on; 0 for one that does not play.
pub fn setup(stacks: &[u64], dealer: u8, blinds: (u64, u64)) -> Setup {
    let mut all = [None; 9];
    for (place, stack) in stacks.iter().enumerate() {
        all[place] = (*stack > 0).then_some(*stack);
    }
    Setup {
        stacks: all,
        dealer: seat(dealer),
        small_blind: blinds.0,
        big_blind: blinds.1,
    }
}

/// The deck that deals these cards to these players, who are given from the
/// left of the dealer, and then the board.
pub fn deck(own: &[&str], board: &str) -> Deck {
    let own: Vec<[Card; 2]> = own.iter().map(|names| cards(names)).collect();
    let mut order: Vec<_> = own.iter().map(|two| two[0]).collect();
    order.extend(own.iter().map(|two| two[1]));
    order.extend(cards::<5>(board));
    let rest: Vec<_> = Card::ALL
        .into_iter()
        .filter(|card| !order.contains(card))
        .collect();
    order.extend(rest);
    Deck::in_order(order.try_into().unwrap()).unwrap()
}

/// A hand in the middle of a test.
pub struct Game {
    pub hand: Hand,
    /// What the last step brought about.
    pub last: Happened,
}

impl Game {
    pub fn new(setup: &Setup, deck: &Deck) -> Self {
        let (hand, last) = Hand::start(setup, deck).unwrap();
        Self { hand, last }
    }

    /// One in which the cards do not matter.
    pub fn blind(stacks: &[u64], dealer: u8, blinds: (u64, u64)) -> Self {
        Self::new(
            &setup(stacks, dealer, blinds),
            &Deck::in_order(Card::ALL).unwrap(),
        )
    }

    pub fn act(&mut self, number: u8, action: Action) -> &mut Self {
        self.last = self.hand.act(seat(number), action).unwrap();
        self
    }

    pub fn fold(&mut self, number: u8) -> &mut Self {
        self.act(number, Action::Fold)
    }

    pub fn check(&mut self, number: u8) -> &mut Self {
        self.act(number, Action::Check)
    }

    pub fn call(&mut self, number: u8) -> &mut Self {
        self.act(number, Action::Call)
    }

    pub fn raise(&mut self, number: u8, to: u64) -> &mut Self {
        self.act(number, Action::RaiseTo(to))
    }

    /// Why this is not allowed; that it changed nothing is seen to.
    pub fn refused(&mut self, number: u8, action: Action) -> ActError {
        let before = self.hand.clone();
        let error = self.hand.act(seat(number), action).unwrap_err();
        assert!(
            self.hand == before,
            "{action:?} was refused and changed something"
        );
        error
    }

    /// Who is next, what they have to call, and how they may raise.
    pub fn next(&self) -> (u8, u64, Raise) {
        let choices = self.hand.choices().expect("the hand is over");
        (choices.seat.number(), choices.call, choices.raise)
    }

    /// The least and the most of a raise.
    pub fn range(&self) -> (u64, u64) {
        match self.next().2 {
            Raise::Between { least, most, .. } => (least, most),
            other => panic!("{other:?}"),
        }
    }

    /// The events of the last step, as a watcher sees them.
    pub fn told(&self) -> Vec<Event> {
        self.hand.seen_by(&self.last, Viewer::Watcher).events
    }

    pub fn table(&self) -> Table {
        self.hand
            .seen_by(&Happened::nothing(), Viewer::Watcher)
            .table
    }

    pub fn is_over(&self) -> bool {
        matches!(self.table().stage, Stage::Over(_))
    }

    /// The chips of those who play, by the number of the seat.
    pub fn stacks(&self) -> Vec<u64> {
        self.table().seats.iter().map(|seat| seat.stack).collect()
    }
}

/// SplitMix64: the same numbers from the same seed.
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

    pub fn deck(&mut self) -> Deck {
        Deck::shuffled(|bytes| bytes.fill_with(|| self.next() as u8)).unwrap()
    }

    /// The cards in some order.
    pub fn cards(&mut self) -> [Card; 52] {
        let mut cards = Card::ALL;
        self.shuffle(&mut cards);
        cards
    }

    pub fn shuffle<T>(&mut self, things: &mut [T]) {
        for last in (1..things.len()).rev() {
            things.swap(last, self.between(0, last as u64) as usize);
        }
    }
}

/// What five cards are worth, reckoned without anything of the crate: the kind
/// from 0 to 8, and the ranks by how often they are there and how high.
pub fn plain_worth(five: [Card; 5]) -> (u8, Vec<u8>) {
    let mut ranks = five.map(|card| card.rank as u8 + 2);
    ranks.sort_unstable_by(|a, b| b.cmp(a));
    let times = |rank: u8| ranks.iter().filter(|other| **other == rank).count();
    let mut order = ranks.to_vec();
    order.sort_by_key(|rank| std::cmp::Reverse((times(*rank), *rank)));
    let shape: Vec<_> = order.iter().map(|rank| times(*rank)).collect();

    let flush = five.iter().all(|card| card.suit == five[0].suit);
    let wheel = ranks == [14, 5, 4, 3, 2];
    let straight = wheel || (shape[0] == 1 && ranks[0] - ranks[4] == 4);
    if wheel {
        order = vec![5, 4, 3, 2, 1];
    }
    let kind = match (straight, flush, shape.as_slice()) {
        (true, true, _) => 8,
        (_, _, [4, ..]) => 7,
        (_, _, [3, 3, 3, 2, 2]) => 6,
        (_, true, _) => 5,
        (true, _, _) => 4,
        (_, _, [3, ..]) => 3,
        (_, _, [2, 2, 2, 2, 1]) => 2,
        (_, _, [2, ..]) => 1,
        _ => 0,
    };
    (kind, order)
}

/// All ways to take five of these cards.
pub fn fives(cards: [Card; 7]) -> impl Iterator<Item = [Card; 5]> {
    (0..7).flat_map(move |one| {
        (0..one).map(move |two| {
            let left = (0..7).filter(|place| *place != one && *place != two);
            let five: Vec<_> = left.map(|place| cards[place]).collect();
            five.try_into().unwrap()
        })
    })
}
