//! Random hands, and what holds after every step of each.

use std::collections::BTreeMap;

use poker_rules::{
    ActError, Action, Card, Choices, Deck, Ending, Event, Hand, Happened, MOST_CHIPS, Raise, Seat,
    Setup, Stage, Viewer,
};

use crate::support::{Random, fives, plain_worth, seat};

/// Many in a test build, and fifty times as many with optimisation.
const HANDS: usize = if cfg!(debug_assertions) {
    6_000
} else {
    300_000
};

/// Something whoever is next may do.
pub fn allowed(random: &mut Random, choices: &Choices) -> Action {
    let check_or_call = if choices.call == 0 {
        Action::Check
    } else {
        Action::Call
    };
    match (random.between(0, 9), choices.raise) {
        (0..=1, _) => Action::Fold,
        (7.., Raise::AllIn { to }) => Action::RaiseTo(to),
        (7, Raise::Between { least, .. }) => Action::RaiseTo(least),
        (8, Raise::Between { least, most, .. }) => Action::RaiseTo(random.between(least, most)),
        (9, Raise::Between { half_pot, .. }) => Action::RaiseTo(half_pot),
        _ => check_or_call,
    }
}

/// Something they may not do, and who tries it.
fn not_allowed(random: &mut Random, choices: &Choices) -> (Seat, Action) {
    let any = [
        Action::Fold,
        Action::Check,
        Action::Call,
        Action::RaiseTo(random.next()),
    ];
    let other = seat(((u64::from(choices.seat.number()) + random.between(1, 8)) % 9) as u8);
    let wrong_raise = match choices.raise {
        Raise::No => random.next(),
        Raise::AllIn { to } => [to - 1, to + 1][random.between(0, 1) as usize],
        Raise::Between { least, most, .. } => {
            [least - 1, most + 1, 0, u64::MAX][random.between(0, 3) as usize]
        }
    };
    match random.between(0, 2) {
        0 => (other, any[random.between(0, 3) as usize]),
        1 => (
            choices.seat,
            if choices.call == 0 {
                Action::Call
            } else {
                Action::Check
            },
        ),
        _ => (choices.seat, Action::RaiseTo(wrong_raise)),
    }
}

/// A plain account of the same hand, kept from what is told.
struct Ledger {
    /// By the number of the seat: what they came with.
    came_with: BTreeMap<u8, u64>,
    /// From the left of the dealer.
    order: Vec<u8>,
    stacks: BTreeMap<u8, u64>,
    /// What each put in on this street, and in the whole hand.
    street: BTreeMap<u8, u64>,
    put_in: BTreeMap<u8, u64>,
    folded: Vec<u8>,
}

impl Ledger {
    fn new(setup: &Setup) -> Self {
        let came_with: BTreeMap<u8, u64> = (0..9)
            .filter_map(|number| Some((number, setup.stacks[number as usize]?)))
            .collect();
        let dealer = setup.dealer.number();
        let around = (1..=9).map(|step| (dealer + step) % 9);
        let none: BTreeMap<_, _> = came_with.keys().map(|number| (*number, 0)).collect();
        Self {
            order: around
                .filter(|number| came_with.contains_key(number))
                .collect(),
            stacks: came_with.clone(),
            came_with,
            street: none.clone(),
            put_in: none,
            folded: Vec::new(),
        }
    }

    fn follow(&mut self, event: &Event) {
        match event {
            Event::Bet {
                seat,
                chips,
                bet,
                all_in,
                ..
            } => {
                let number = seat.number();
                let stack = self.stacks.get_mut(&number).unwrap();
                *stack = stack.checked_sub(*chips).expect("no stack is negative");
                assert_eq!(*all_in, *stack == 0);
                *self.street.get_mut(&number).unwrap() += chips;
                assert_eq!(self.street[&number], *bet);
                *self.put_in.get_mut(&number).unwrap() += chips;
            }
            Event::Folded(seat) => self.folded.push(seat.number()),
            Event::UncalledBack { seat, chips } => {
                // The most on this street, by what nobody matched.
                let number = seat.number();
                let others = self.street.iter().filter(|(other, _)| **other != number);
                let matched = others.map(|(_, chips)| *chips).max().unwrap();
                assert_eq!(self.street[&number] - matched, *chips);
                assert!(*chips > 0);
                *self.street.get_mut(&number).unwrap() -= chips;
                *self.put_in.get_mut(&number).unwrap() -= chips;
                *self.stacks.get_mut(&number).unwrap() += chips;
            }
            Event::OnTheTable { .. } => {
                self.street.values_mut().for_each(|chips| *chips = 0);
            }
            Event::Won(won) => {
                for share in &won.shares {
                    *self.stacks.get_mut(&share.seat.number()).unwrap() += share.chips;
                }
            }
            _ => {}
        }
    }

    /// The pots, peeled off from below: each time as much from everybody who has
    /// some left as the one with the least has.
    fn pots(&self, mut left: BTreeMap<u8, u64>) -> Vec<(u64, Vec<u8>)> {
        let mut pots: Vec<(u64, Vec<u8>)> = Vec::new();
        while let Some(least) = left.values().copied().filter(|chips| *chips > 0).min() {
            let givers: Vec<_> = self
                .order
                .iter()
                .copied()
                .filter(|number| left[number] > 0)
                .collect();
            for number in &givers {
                *left.get_mut(number).unwrap() -= least;
            }
            let chips = least * givers.len() as u64;
            let mut seats = givers;
            seats.retain(|number| !self.folded.contains(number));
            match pots.last_mut() {
                Some(last) if last.1 == seats || seats.is_empty() => last.0 += chips,
                _ => pots.push((chips, seats)),
            }
        }
        pots
    }

    /// What everybody has when all pots are shared, from the deck alone.
    fn paid_out(&self, deck: &[Card; 52]) -> BTreeMap<u8, u64> {
        let count = self.order.len();
        let worth = |number: &u8| {
            let place = self.order.iter().position(|other| other == number).unwrap();
            let board = &deck[2 * count..2 * count + 5];
            let seven = [&[deck[place], deck[count + place]], board].concat();
            fives(seven.try_into().unwrap())
                .map(plain_worth)
                .max()
                .unwrap()
        };
        let mut stacks: BTreeMap<_, _> = self
            .came_with
            .iter()
            .map(|(seat, chips)| (*seat, chips - self.put_in[seat]))
            .collect();
        for (mut chips, seats) in self.pots(self.put_in.clone()) {
            let best = seats.iter().map(worth).max();
            let winners: Vec<_> = seats
                .iter()
                .filter(|number| Some(worth(number)) == best)
                .collect();
            let each = chips / winners.len() as u64;
            for number in &winners {
                *stacks.get_mut(number).unwrap() += each;
                chips -= each;
            }
            for number in winners.iter().take(chips as usize) {
                *stacks.get_mut(number).unwrap() += 1;
            }
        }
        stacks
    }
}

/// From one chip to the most there can be, and often nearly equal ones.
fn some_setup(random: &mut Random) -> Setup {
    let count = random.between(2, 9) as usize;
    let mut seats: Vec<_> = (0..9).collect();
    random.shuffle(&mut seats);
    let most = [3, 40, 2_000, 1_000_000, MOST_CHIPS][random.between(0, 4) as usize];
    let mut stacks = [None; 9];
    for place in &seats[..count] {
        stacks[*place] = Some(random.between(1, most));
    }
    let big_blind = random.between(1, (most / 20).max(2));
    Setup {
        stacks,
        dealer: seat(seats[0] as u8),
        small_blind: random.between(big_blind.div_ceil(2), big_blind),
        big_blind,
    }
}

/// What must hold whatever happened before.
fn holds(hand: &Hand, ledger: &Ledger) {
    let table = hand.seen_by(&Happened::nothing(), Viewer::Watcher).table;
    let stacks: u64 = table.seats.iter().map(|seat| seat.stack + seat.bet).sum();
    let pots: u64 = table.pots.iter().map(|pot| pot.chips).sum();
    assert_eq!(stacks + pots, ledger.came_with.values().sum(), "{table:?}");

    let seats: BTreeMap<_, _> = table
        .seats
        .iter()
        .map(|seat| (seat.seat.number(), seat.stack))
        .collect();
    assert_eq!(seats, ledger.stacks, "{table:?}");
    let Stage::Next(choices) = table.stage else {
        assert!(hand.is_over());
        return;
    };
    // Whoever is next is in the hand, has chips and owes something or may bet.
    let next = table
        .seats
        .iter()
        .find(|seat| seat.seat == choices.seat)
        .unwrap();
    assert!(!next.folded && next.stack > 0 && choices.call <= next.stack);
    assert!(choices.call > 0 || choices.raise != Raise::No, "{table:?}");
    let before = ledger
        .put_in
        .iter()
        .map(|(seat, chips)| (*seat, chips - ledger.street[seat]));
    let plain = ledger.pots(before.collect());
    let told = table.pots.iter().map(|pot| {
        (
            pot.chips,
            pot.seats
                .iter()
                .map(|seat| seat.number())
                .collect::<Vec<_>>(),
        )
    });
    assert_eq!(told.collect::<Vec<_>>(), plain, "{table:?}");
}

/// Plays one hand to its end, or gives it up on the way.
fn play(random: &mut Random) -> Ending {
    let setup = some_setup(random);
    let order = random.cards();
    let (mut hand, happened) = Hand::start(&setup, &Deck::in_order(order).unwrap()).unwrap();
    let mut ledger = Ledger::new(&setup);
    let follow = |ledger: &mut Ledger, hand: &Hand, happened: &Happened| {
        let seen = hand.seen_by(happened, Viewer::Watcher);
        seen.events.iter().for_each(|event| ledger.follow(event));
        holds(hand, ledger);
        seen.table.stage
    };
    let mut stage = follow(&mut ledger, &hand, &happened);

    let (mut steps, mut raises) = (0, 0);
    while let Stage::Next(choices) = stage {
        let (who, wrong) = not_allowed(random, &choices);
        let before = hand.clone();
        let error = hand.act(who, wrong).expect_err("not allowed");
        assert!(hand == before, "{error} changed something");
        if random.between(0, 200) == 0 {
            hand.break_off().unwrap();
            let stacks: BTreeMap<_, _> = hand
                .stacks()
                .map(|(seat, chips)| (seat.number(), chips))
                .collect();
            assert_eq!(stacks, ledger.came_with);
            return Ending::BrokenOff;
        }

        let action = allowed(random, &choices);
        steps += 1;
        raises += usize::from(matches!(action, Action::RaiseTo(_)));
        // Each player at most once a street, and once more for each raise.
        assert!(steps <= ledger.order.len() * (4 + raises), "{hand:?}");
        let happened = hand.act(choices.seat, action).unwrap();
        stage = follow(&mut ledger, &hand, &happened);
    }
    assert_eq!(
        hand.act(setup.dealer, Action::Fold),
        Err(ActError::HandOver)
    );
    assert_eq!(ledger.stacks, ledger.paid_out(&order));
    let Stage::Over(ending) = stage else {
        unreachable!()
    };
    ending
}

#[test]
fn whatever_is_played_the_chips_add_up() {
    let mut random = Random(2_027);
    let (mut showdowns, mut side_pots, mut shared, mut folded, mut broken_off) = (0, 0, 0, 0, 0);
    for _ in 0..HANDS {
        match play(&mut random) {
            Ending::Showdown { won, .. } => {
                showdowns += 1;
                side_pots += usize::from(won.len() > 2);
                shared += usize::from(won.iter().any(|won| won.shares.len() > 1));
            }
            Ending::Uncontested { .. } => folded += 1,
            Ending::BrokenOff => broken_off += 1,
        }
    }
    // All kinds of hands were among them.
    let seen = [showdowns, side_pots, shared, folded, broken_off];
    println!("showdowns, with side pots, shared, folded, given up: {seen:?} of {HANDS}");
    assert!(seen.iter().all(|times| *times > HANDS / 200), "{seen:?}");
}
