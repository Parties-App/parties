//! What a page is told, and that it is enough for everything a page shows.

use std::collections::BTreeMap;

use parties_plugin::MemberId;
use parties_plugin::server::Value;
use poker_rules::{Called, Ending, Event, MOST_CHIPS, Rank, Stage, Viewer};

use super::support::{Game, Random, choice, deal_next, deck, seat};
use crate::session::{MAX_PEOPLE, Person, Place, Session, Stake};
use crate::settings::Settings;
use crate::table::{PAUSE_MS, SEAT_KEPT_MS, TELL_EACH_MS, Table};
use crate::talk::{Act, HandState, MAX_WATCHERS_NAMED, Next, State};

/// The most bytes of a message to a page.
const MAX_MESSAGE_LEN: usize = parties_plugin::server::MAX_MESSAGE_LEN;

/// Reckons the chips of a hand from what happened in it alone, as a page has to
/// that moves them.
#[derive(Default)]
pub struct Follower {
    hand: u64,
    /// By the number of the seat: behind the bet, and the bet.
    chips: BTreeMap<u8, (u64, u64)>,
    board: usize,
}

impl Follower {
    /// Follows the next state, and sees that it is where the events lead.
    pub fn follow(&mut self, state: &State) {
        let Some(HandState { seen, players, .. }) = &state.hand else {
            return;
        };
        let table = &seen.table;
        let is_new_hand = self.hand != state.turn.hand;
        let is_told_from_its_start = matches!(seen.events.first(), Some(Event::Bet { .. }))
            && seen
                .events
                .iter()
                .any(|event| matches!(event, Event::Dealt(_)));
        if is_new_hand && is_told_from_its_start {
            // What they came with is what they have now and what they bet.
            let bets = |seat| {
                let of_seat = seen.events.iter().filter_map(move |event| match event {
                    Event::Bet {
                        seat: who, chips, ..
                    } if *who == seat => Some(*chips),
                    _ => None,
                });
                of_seat.sum::<u64>()
            };
            let came_with = table.seats.iter().map(|one| {
                let won = won(table, one.seat.number()) + back(&seen.events, one.seat.number());
                (one.seat.number(), (one.stack + bets(one.seat) - won, 0))
            });
            self.chips = came_with.collect();
            self.board = 0;
        } else if is_new_hand || self.chips.is_empty() {
            // Opened in the middle of it.
            let now = table.seats.iter();
            self.chips = now
                .map(|one| (one.seat.number(), (one.stack, one.bet)))
                .collect();
            self.board = table.board.len();
            assert!(seen.events.is_empty());
        }
        self.hand = state.turn.hand;
        for event in &seen.events {
            self.happens(event);
        }
        for one in &table.seats {
            assert_eq!(
                self.chips[&one.seat.number()],
                (one.stack, one.bet),
                "{state:?}"
            );
        }
        assert_eq!(self.board, table.board.len());
        assert_eq!(players.len(), table.seats.len());
    }

    fn happens(&mut self, event: &Event) {
        let mut change = |number: u8, change: &dyn Fn(&mut (u64, u64))| {
            change(self.chips.get_mut(&number).expect("they play"));
        };
        match event {
            Event::Bet { seat, chips, .. } => change(seat.number(), &|(stack, bet)| {
                *stack -= chips;
                *bet += chips;
            }),
            Event::UncalledBack { seat, chips } => change(seat.number(), &|(stack, bet)| {
                *bet -= chips;
                *stack += chips;
            }),
            Event::Collected { .. } => self.chips.values_mut().for_each(|(_, bet)| *bet = 0),
            Event::OnTheTable { cards, .. } => self.board += cards.len(),
            Event::Won(won) => {
                for share in &won.shares {
                    change(share.seat.number(), &|(stack, _)| *stack += share.chips);
                }
            }
            _ => {}
        }
    }
}

fn won(table: &poker_rules::Table, number: u8) -> u64 {
    let pots = match &table.stage {
        Stage::Over(Ending::Uncontested { won }) => std::slice::from_ref(won),
        Stage::Over(Ending::Showdown { won, .. }) => won,
        _ => &[],
    };
    let shares = pots.iter().flat_map(|pot| &pot.shares);
    let of_seat = shares.filter(|share| share.seat.number() == number);
    of_seat.map(|share| share.chips).sum()
}

fn back(events: &[Event], number: u8) -> u64 {
    let back = events.iter().filter_map(|event| match event {
        Event::UncalledBack { seat, chips } if seat.number() == number => Some(*chips),
        _ => None,
    });
    back.sum()
}

#[test]
fn who_opens_a_page_in_the_middle_gets_the_state_alone() {
    let mut game = Game::dealt(3, &[]);
    game.raise(200);
    game.open(3);
    let late = game.page(3);
    assert_eq!(late.told.len(), 1);
    let hand = late.last().hand.as_ref().expect("a hand");
    assert!(hand.seen.events.is_empty());
    assert_eq!(hand.seen.viewer, Viewer::Seat(seat(2)));
    assert!(hand.seen.table.own.is_some(), "and their own cards");
    // And from then on what happens, as the others.
    game.call();
    let hand = game.page(3).last().hand.as_ref().expect("a hand");
    assert!(matches!(
        hand.seen.events[..],
        [Event::Bet { chips: 190, .. }, Event::Next(_)]
    ));
}

#[test]
fn what_happened_is_told_once_and_in_order() {
    let mut game = Game::dealt(2, &[]);
    game.call();
    game.check();
    game.check();
    game.fold();
    let kinds = |member| -> String {
        let events = game.events(member);
        let kind = |event: &Event| match event {
            Event::Bet { .. } => 'b',
            Event::Dealt(_) => 'd',
            Event::Next(_) => 'n',
            Event::Checked(_) => 'c',
            Event::Folded(_) => 'f',
            Event::UncalledBack { .. } => 'u',
            Event::Collected { .. } => 'p',
            Event::OnTheTable { .. } => 't',
            Event::Shown(_) => 's',
            Event::Won(_) => 'w',
            Event::BrokenOff => 'x',
        };
        events.iter().map(kind).collect()
    };
    // Blinds, cards; call; check, flop; check; fold.
    for member in [1, 2] {
        assert_eq!(
            kinds(member),
            "bbddddn".to_owned() + "bn" + "cptn" + "cn" + "fw"
        );
    }
}

/// Who comes and goes may do so a hundred times in a second.
#[test]
fn what_is_no_step_of_a_hand_is_told_once_a_second_and_then_all_of_it() {
    let mut game = Game::of(2, &[]);
    game.pass(2 * TELL_EACH_MS);
    let told = |game: &Game| game.page(1).told.len();
    let before = told(&game);
    for member in 100..160 {
        game.open(member);
    }
    assert_eq!(told(&game), before + 1, "the first of them at once");
    assert_eq!(game.page(1).last().watchers.count, 1);
    game.pass(TELL_EACH_MS - 1);
    assert_eq!(told(&game), before + 1);
    game.pass(1);
    assert_eq!(told(&game), before + 2);
    let watchers = &game.page(1).last().watchers;
    assert_eq!(
        (watchers.count, watchers.members.len()),
        (60, MAX_WATCHERS_NAMED)
    );
    game.pass(TELL_EACH_MS);
    assert_eq!(
        told(&game),
        before + 2,
        "nothing is told when nothing changed"
    );
}

#[test]
fn a_hand_that_goes_on_is_told_at_once_with_all_that_waited() {
    let mut game = Game::dealt(2, &[]);
    game.open(7);
    game.call();
    assert_eq!(game.page(2).last().watchers.members, [7]);
    assert_eq!(game.page(7).last().turn, game.state().turn);
}

#[test]
fn the_line_says_who_is_next_or_what_is_waited_for() {
    let mut game = Game::new();
    assert_eq!(game.line(), "line-empty");
    game.sit(1, 0);
    assert_eq!(game.line(), "line-waiting");
    game.sit(2, 1);
    game.sit(3, 2);
    assert_eq!(game.line(), "line-between(players: 3)");
    game.pass(PAUSE_MS);
    assert_eq!(game.line(), "line-to-play(players: 3, next: 1)");
    game.fold();
    assert_eq!(game.line(), "line-to-play(players: 3, next: 2)");
    game.fold();
    assert_eq!(game.line(), "line-between(players: 3)");
    for member in [1, 2, 3] {
        game.press(member, Act::Leave);
    }
    assert_eq!(game.line(), "line-empty");
    game.restart(true);
    assert_eq!(game.line(), "line-empty", "a server that starts has none");
}

/// The states of `docs/design/specs/plugins.md`, each with the numbers it
/// shows, read from what a page is told and from nothing else.
#[test]
fn every_state_of_the_design_can_be_made_of_what_is_told() {
    let once = ("buy-in-again", Value::Toggle(true));
    let mut game = Game::with(&[once, ("blinds-grow", choice("10"))]);
    let opened = game.now();
    game.open(1);
    // "Everybody gets 2,000 play chips", with "Sit down".
    let state = game.page(1).last().clone();
    assert!(state.seats.is_empty() && state.you.sit_down);
    assert_eq!(state.terms.stack, 2_000);

    // "You are the first."
    game.sit(1, 0);
    let state = game.page(1).last();
    assert_eq!((state.seats.len(), &state.next), (1, &Next::Players));

    // "You are watching. Two seats are free."
    for member in 2..=7 {
        game.sit(member, member as u8 - 1);
    }
    game.open(8);
    let state = game.page(8).last();
    assert_eq!(9 - state.seats.len(), 2);
    assert!(state.you.sit_down && state.seats.iter().all(|one| one.member != 8));

    // Blinds, the dealer, whose turn it is and the ring around them.
    let aces = [
        "As Ah", "Ks Kh", "2c 7d", "3c 8d", "4c 9d", "5c Td", "6c Jd",
    ];
    // From the left of the dealer, who is the seat 0.
    deal_next(
        [deck(
            &[
                aces[1], aces[2], aces[3], aces[4], aces[5], aces[6], aces[0],
            ],
            "Qs Qh Ac 2d 3h",
        )],
        1,
    );
    game.next_hand();
    let state = game.page(8).last().clone();
    let hand = state.hand.as_ref().expect("a hand");
    assert_eq!((hand.seen.table.dealer, hand.next()), (seat(0), Some(4)));
    assert_eq!(hand.time.end_ms, game.now() + 30_000);
    assert_eq!((state.terms.blinds.small, state.terms.blinds.big), (10, 20));
    let growth = state.terms.growth.expect("they grow");
    assert_eq!(
        (growth.to.big, growth.time.end_ms),
        (40, game.now() + 595_000)
    );

    // "Nora is next. Dario lost the connection. The seat is kept for 4:12."
    game.close(7);
    game.pass(48_000);
    let away = game.page(8).last().seats.iter().find(|one| one.member == 7);
    let away = away.and_then(|one| one.away).expect("they are away");
    assert!(!away.has_page);
    let away = away.kept;
    assert_eq!(away.end_ms - game.now(), SEAT_KEPT_MS - 48_000);

    // "You are all in. Nora has 0:06 to call with the last 1,880, or to fold."
    while let Some(next) = game.next().filter(|next| *next != 1) {
        match next {
            7 => game.pass(30_000),
            _ => game.fold(),
        }
    }
    game.raise(2_000);
    game.pass(24_000);
    let state = game.page(1).last().clone();
    let hand = state.hand.as_ref().expect("a hand");
    let Stage::Next(choices) = hand.seen.table.stage else {
        panic!("{hand:?}");
    };
    assert_eq!((hand.next(), choices.call), (Some(2), 1_990));
    assert_eq!(hand.time.end_ms - game.now(), 6_000);
    assert!(hand.seen.table.seats[0].all_in);
    // The own hand is called by its name.
    assert_eq!(
        hand.seen.table.own.expect("their cards").called,
        Called::Pair(Rank::Ace)
    );

    // "You win 4,020. Full house, aces and queens. The next hand starts in ..."
    game.call();
    game.fold();
    let state = game.page(1).last().clone();
    let hand = state.hand.as_ref().expect("its end");
    let Stage::Over(Ending::Showdown { won, .. }) = &hand.seen.table.stage else {
        panic!("{hand:?}");
    };
    let share = won[0].shares[0];
    assert_eq!((share.seat, share.chips), (seat(0), 4_020));
    let called = Called::FullHouse {
        three: Rank::Ace,
        pair: Rank::Queen,
    };
    assert_eq!(share.best.expect("it was shown").called, called);
    let Next::Hand(next) = state.next else {
        panic!("{:?}", state.next);
    };
    assert!(next.end_ms > game.now());

    // "You are out of chips. Buy in again for 2,000."
    let state = game.page(2).last().clone();
    assert!(state.you.buy_in);
    assert_eq!(state.seats[1].chips, 0);
    // And for how long the seat is kept for that.
    let out = state.seats[1].out.expect("they have no chips");
    assert_eq!(out.end_ms, game.now() + SEAT_KEPT_MS);

    // The session: since when, how many hands, who won and lost what, and how
    // often they bought in.
    game.press(2, Act::BuyIn);
    let session = &game.page(2).last().session;
    assert_eq!((session.since_ms, session.hands), (opened, 1));
    let people: Vec<_> = session
        .people
        .iter()
        .map(|one| (one.chips, one.buy_ins, one.bought_in))
        .collect();
    assert_eq!(
        people[..3],
        [(2_020, 1, 2_000), (-2_000, 2, 4_000), (-20, 1, 2_000)]
    );
    assert_eq!(game.page(2).last().watchers.members, [7, 8][1..]);
}

/// 256 people with the largest numbers there are, nine of them all in with nine
/// different stacks: what the first of them is told from turn to turn. The last
/// of these states ends the hand.
pub fn largest_session() -> Vec<State> {
    let large = |place: usize| MemberId::MAX - place as u64;
    let person = |place: usize| {
        let seat = (place < 9).then(|| Place::new(seat(place as u8)));
        let chips = MOST_CHIPS / MAX_PEOPLE as u64 - place as u64;
        Person {
            chips,
            aside: 0,
            bought_in: chips,
            buy_ins: u32::MAX,
            stake: Stake::Played,
            place: seat,
            ..Person::new(large(place))
        }
    };
    let now = 1_790_000_000_000;
    let mut session = Session::new(now);
    session.hands = u32::MAX - 1;
    session.people = (0..MAX_PEOPLE).map(person).collect();
    // As large a balance as there can be, for everybody.
    for pair in session.people.chunks_mut(2) {
        pair[0].bought_in += pair[1].chips;
        pair[1].bought_in = 0;
    }
    assert!(session.is_sound());
    let settings = Settings {
        growth_ms: Some(600_000),
        ..Settings::default()
    };
    let mut table = Table::new(session, settings, now);
    for place in 0..MAX_PEOPLE {
        table.opened(place as u64, large(place), now);
    }
    // All suits alike, so that as many as can be share as many pots.
    let deck = poker_rules::Deck::in_order(Random(3).cards()).expect("every card once");
    table
        .wake(now + PAUSE_MS, || Ok(deck.clone()))
        .expect("a hand");
    table.told(now + PAUSE_MS);
    let mut told = Vec::new();
    while let Some(next) = table.telling().to(0).hand.and_then(|hand| hand.next()) {
        let turn = table.telling().to(next);
        let hand = turn.hand.expect("a hand").seen.table;
        let Stage::Next(choices) = hand.stage else {
            break;
        };
        let action = match choices.raise {
            poker_rules::Raise::Between { most, .. } => poker_rules::Action::RaiseTo(most),
            poker_rules::Raise::AllIn { to } => poker_rules::Action::RaiseTo(to),
            poker_rules::Raise::No => poker_rules::Action::Call,
        };
        let press = crate::talk::Press {
            seen: turn.turn,
            stack: turn.terms.stack,
            act: Act::Play(action),
        };
        table.press(next, press, now + PAUSE_MS);
        told.push(table.telling().to(large(0)));
        table.told(now + PAUSE_MS);
    }
    told
}

#[test]
fn the_longest_state_there_can_be_is_far_from_the_limit() {
    let mut longest = 0;
    for state in largest_session() {
        longest = longest.max(postcard::to_allocvec(&state).expect("written").len());
        if state.is_over() {
            let Some(hand) = &state.hand else { break };
            let Stage::Over(Ending::Showdown { shown, won }) = &hand.seen.table.stage else {
                panic!("{hand:?}");
            };
            assert_eq!((shown.len(), won.len()), (9, 8));
        }
    }
    println!("the longest state has {longest} bytes of {MAX_MESSAGE_LEN}");
    assert!((6_000..MAX_MESSAGE_LEN / 4).contains(&longest), "{longest}");
}
