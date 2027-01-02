//! What is told of each step, in order: all the page needs to move things.

use poker_rules::{
    Best, Choices, Dealt, Ending, Event, Pot, PotWon, Raise, Seat, Share, Shown, Stage, Street,
    Viewer, Why,
};

use crate::support::{Game, card, cards, deck, seat, setup};

fn bet(number: u8, why: Why, chips: u64, bet: u64) -> Event {
    Event::Bet {
        seat: seat(number),
        why,
        chips,
        bet,
        all_in: false,
    }
}

fn next(number: u8, call: u64, least: u64, most: u64, half_pot: u64) -> Event {
    let raise = Raise::Between {
        least,
        most,
        half_pot,
    };
    Event::Next(Choices {
        seat: seat(number),
        call,
        raise,
    })
}

fn in_order(seats: &[u8]) -> Vec<Seat> {
    seats.iter().map(|number| seat(*number)).collect()
}

/// A whole hand, written out as seat 1 sees it.
#[test]
fn a_hand_is_told_from_the_blinds_to_who_wins() {
    let deck = deck(&["Qs Qh", "As 4h", "Kd 5s"], "Qd 9h 9s 2c 3d");
    let mut game = Game::new(&setup(&[500, 500, 90], 0, (5, 10)), &deck);
    let told = |game: &Game| game.hand.seen_by(&game.last, Viewer::Seat(seat(1))).events;
    let dealt = |number, known: Option<&str>| {
        Event::Dealt(Dealt {
            seat: seat(number),
            card: known.map(card),
        })
    };
    assert_eq!(
        told(&game),
        [
            bet(1, Why::SmallBlind, 5, 5),
            bet(2, Why::BigBlind, 10, 10),
            dealt(1, Some("Qs")),
            dealt(2, None),
            dealt(0, None),
            dealt(1, Some("Qh")),
            dealt(2, None),
            dealt(0, None),
            next(0, 10, 20, 500, 22),
        ]
    );
    game.call(0);
    assert_eq!(
        told(&game),
        [bet(0, Why::Call, 10, 10), next(1, 5, 20, 500, 25)]
    );
    game.call(1).check(2);
    let all = || in_order(&[1, 2, 0]);
    assert_eq!(
        told(&game),
        [
            Event::Checked(seat(2)),
            Event::Collected {
                pots: vec![Pot {
                    chips: 30,
                    seats: all()
                }]
            },
            Event::OnTheTable {
                street: Street::Flop,
                cards: cards::<3>("Qd 9h 9s").to_vec()
            },
            next(1, 0, 10, 490, 15),
        ]
    );
    game.raise(1, 200);
    assert_eq!(told(&game)[0], bet(1, Why::Raise, 200, 200));
    game.call(2);
    // 80 were all that seat 2 had.
    let all_in = Event::Bet {
        seat: seat(2),
        why: Why::Call,
        chips: 80,
        bet: 80,
        all_in: true,
    };
    assert_eq!(told(&game)[0], all_in);
    game.fold(0);

    let shown = |number, own: &str| {
        let own = cards::<2>(own);
        let best = Best::of(&[own.to_vec(), cards::<5>("Qd 9h 9s 2c 3d").to_vec()].concat());
        Shown {
            seat: seat(number),
            cards: own,
            best: best.unwrap(),
        }
    };
    let (winner, other) = (shown(1, "Qs Qh"), shown(2, "As 4h"));
    let won = PotWon {
        chips: 190,
        shares: vec![Share {
            seat: seat(1),
            chips: 190,
            best: Some(winner.best),
        }],
    };
    assert_eq!(
        told(&game),
        [
            Event::Folded(seat(0)),
            Event::UncalledBack {
                seat: seat(1),
                chips: 120
            },
            Event::Collected {
                pots: vec![Pot {
                    chips: 190,
                    seats: in_order(&[1, 2])
                }]
            },
            Event::OnTheTable {
                street: Street::Turn,
                cards: vec![card("2c")]
            },
            Event::OnTheTable {
                street: Street::River,
                cards: vec![card("3d")]
            },
            Event::Shown(winner),
            Event::Shown(other),
            Event::Won(won.clone()),
        ]
    );
    // Who comes later is told the same by how the hand stands.
    let stage = Stage::Over(Ending::Showdown {
        shown: vec![winner, other],
        won: vec![won],
    });
    assert_eq!(game.table().stage, stage);
    assert_eq!(game.table().board, cards::<5>("Qd 9h 9s 2c 3d"));
    assert_eq!(game.stacks(), [490, 600, 0]);
    // Seat 2 has nothing left, and is not all in any more.
    assert!(game.table().seats.iter().all(|seat| !seat.all_in));
}

/// Nothing goes into the pot where nobody bet.
#[test]
fn a_street_without_bets_collects_nothing() {
    let mut game = Game::blind(&[500, 500], 0, (5, 10));
    game.call(0).check(1).check(1).check(0);
    let told = game.told();
    assert!(
        matches!(
            told[1],
            Event::OnTheTable {
                street: Street::Turn,
                ..
            }
        ),
        "{told:?}"
    );
}

/// What somebody who comes in the middle is told.
#[test]
fn the_table_can_be_asked_at_any_moment() {
    let mut game = Game::blind(&[500, 500, 0, 40], 0, (5, 10));
    game.call(0).call(1).raise(3, 40).call(0);
    let table = game.table();
    assert_eq!(
        (table.dealer, table.small_blind, table.big_blind),
        (seat(0), 5, 10)
    );
    let seats: Vec<_> = table
        .seats
        .iter()
        .map(|at| (at.seat.number(), at.stack, at.bet, at.folded, at.all_in))
        .collect();
    let expected = [
        (0, 460, 40, false, false),
        (1, 490, 10, false, false),
        (3, 0, 40, false, true),
    ];
    assert_eq!(seats, expected);
    assert_eq!(table.stage, Stage::Next(game.hand.choices().unwrap()));
    assert!(table.pots.is_empty());
    game.fold(1);
    assert!(game.table().seats[1].folded);
    assert!(game.is_over());
}
