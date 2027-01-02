//! Who may know what.

use poker_rules::{Called, Deck, Ending, Event, Hand, Happened, Rank, Stage, Street, Viewer};

use crate::support::{Game, Random, cards, deck, seat, setup};

const OWN: [&str; 3] = ["Qs Qh", "As 4h", "Kd 5s"];
const BOARD: &str = "Qd 9h 9s 2c 3d";

#[test]
fn a_seat_sees_its_own_cards_and_what_they_make() {
    let mut game = Game::new(&setup(&[500, 500, 500], 0, (5, 10)), &deck(&OWN, BOARD));
    let own = |game: &Game, number| {
        game.hand
            .seen_by(&Happened::nothing(), Viewer::Seat(seat(number)))
            .table
            .own
    };
    let before = own(&game, 1).unwrap();
    assert_eq!((before.cards, before.best), (cards(OWN[0]), None));
    assert_eq!(before.called, Called::Pair(Rank::Queen));
    assert_eq!(own(&game, 2).unwrap().called, Called::HighCard(Rank::Ace));
    assert_eq!(own(&game, 5), None);
    assert_eq!(game.table().own, None);

    game.call(0).call(1).check(2);
    let after = own(&game, 1).unwrap();
    assert_eq!(
        after.called,
        Called::FullHouse {
            three: Rank::Queen,
            pair: Rank::Nine
        }
    );
    assert_eq!(after.best.unwrap().cards, cards("Qd Qh Qs 9h 9s"));
}

/// Who folded is not shown at the showdown, not even what they would have had.
#[test]
fn who_folded_is_never_shown() {
    let mut game = Game::new(&setup(&[100, 100, 100], 0, (5, 10)), &deck(&OWN, BOARD));
    game.raise(0, 100).fold(1).call(2);
    let seen = game.hand.seen_by(&game.last, Viewer::Watcher);
    let Stage::Over(Ending::Showdown { shown, .. }) = &seen.table.stage else {
        panic!("{seen:?}");
    };
    assert_eq!(
        shown.iter().map(|shown| shown.seat).collect::<Vec<_>>(),
        [seat(2), seat(0)]
    );
    let folded = format!("{:?}", cards::<2>(OWN[0])[0]);
    assert!(format!("{seen:?}").contains(&format!("{:?}", cards::<2>(OWN[1])[0])));
    assert!(!format!("{seen:?}").contains(&folded));
}

/// Printed, a hand, a deck and what happened are the same whatever the cards.
#[test]
fn what_is_secret_is_not_printed() {
    let mut random = Random(3);
    let printed: Vec<_> = (0..20)
        .map(|_| {
            let deck = random.deck();
            let (hand, happened) = Hand::start(&setup(&[90; 9], 0, (5, 10)), &deck).unwrap();
            format!("{hand:?} {happened:?} {deck:?} {hand:#?}")
        })
        .collect();
    assert!(printed.iter().all(|other| *other == printed[0]));
    assert!(printed[0].contains("dealer"));
    assert!(!printed[0].contains("rank"));
}

/// What a seat sees says whose it is, holds its cards, and prints none of them.
#[test]
fn what_a_seat_sees_is_its_own_and_does_not_print_its_cards() {
    let mut random = Random(5);
    let printed: Vec<_> = (0..20)
        .map(|_| {
            let (hand, happened) =
                Hand::start(&setup(&[90; 3], 0, (5, 10)), &random.deck()).unwrap();
            let seen = hand.seen_by(&happened, Viewer::Seat(seat(1)));
            assert_eq!(seen.viewer, Viewer::Seat(seat(1)));
            let own = seen.table.own.unwrap();
            let dealt: Vec<_> = seen
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Dealt(dealt) => dealt.card,
                    _ => None,
                })
                .collect();
            assert_eq!(dealt, own.cards);
            format!("{seen:?} {seen:#?}")
        })
        .collect();
    assert!(printed[0].contains("Own") && printed[0].contains("Dealt"));
    assert!(printed.iter().all(|other| *other == printed[0]));
    assert!(!printed[0].contains("rank"));
    let (hand, happened) = Hand::start(&setup(&[90; 3], 0, (5, 10)), &random.deck()).unwrap();
    assert_eq!(
        hand.seen_by(&happened, Viewer::Watcher).viewer,
        Viewer::Watcher
    );
}

/// The cards seat `viewer` can know when `steps` were played, by their place in
/// the deck: its own, those on the table, and those shown.
fn known_places(hand: &Hand, count: usize, own: usize, order: &[u8]) -> Vec<usize> {
    let table = hand.seen_by(&Happened::nothing(), Viewer::Watcher).table;
    let mut players = vec![own];
    if let Stage::Over(Ending::Showdown { .. }) = table.stage {
        let in_it = table
            .seats
            .iter()
            .filter(|seat| !seat.folded)
            .map(|seat| seat.seat.number());
        players.extend(in_it.map(|seat| order.iter().position(|other| *other == seat).unwrap()));
    }
    let of_players = players.into_iter().flat_map(|place| [place, count + place]);
    // By the street, and not by what the hand says is on the table.
    let on_the_table = match table.street {
        Street::BeforeFlop => 0,
        Street::Flop => 3,
        Street::Turn => 4,
        Street::River => 5,
    };
    of_players
        .chain(2 * count..2 * count + on_the_table)
        .collect()
}

/// A seat is told the same whatever the cards are that it may not know: after
/// each step the hand is played again with those cards in another order.
#[test]
fn a_seat_learns_nothing_of_the_cards_it_may_not_know() {
    let mut random = Random(11);
    let mut shown = 0;
    for _ in 0..400 {
        let count = random.between(2, 9) as usize;
        let stacks: Vec<_> = (0..count).map(|_| random.between(1, 300)).collect();
        let setup = setup(&stacks, 0, (5, 10));
        // From the left of the dealer, who is seat 0.
        let order: Vec<u8> = (1..count as u8).chain([0]).collect();
        let dealt = random.cards();
        let (mut hand, mut happened) =
            Hand::start(&setup, &Deck::in_order(dealt).unwrap()).unwrap();
        let mut actions = Vec::new();
        loop {
            for (own, number) in order.iter().enumerate() {
                let known = known_places(&hand, count, own, &order);
                let hidden: Vec<_> = (0..52).filter(|place| !known.contains(place)).collect();
                let mut others: Vec<_> = hidden.iter().map(|place| dealt[*place]).collect();
                random.shuffle(&mut others);
                let mut other_deck = dealt;
                for (place, card) in hidden.into_iter().zip(others) {
                    other_deck[place] = card;
                }
                let deck = Deck::in_order(other_deck).unwrap();
                let (mut other, mut other_happened) = Hand::start(&setup, &deck).unwrap();
                for (seat, action) in &actions {
                    other_happened.append(other.act(*seat, *action).unwrap());
                }
                let viewer = Viewer::Seat(seat(*number));
                assert_eq!(
                    hand.seen_by(&happened, viewer),
                    other.seen_by(&other_happened, viewer),
                    "{actions:?}"
                );
            }
            let Some(choices) = hand.choices() else {
                break;
            };
            let action = crate::walk::allowed(&mut random, &choices);
            happened.append(hand.act(choices.seat, action).unwrap());
            actions.push((choices.seat, action));
        }
        let seen = hand.seen_by(&happened, Viewer::Watcher);
        shown += seen
            .events
            .iter()
            .filter(|event| matches!(event, Event::Shown(_)))
            .count();
    }
    // Hands that came to a showdown were among them.
    assert!(shown > 400, "{shown}");
}
