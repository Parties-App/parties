//! How a hand ends: with all but one folded, at the showdown, or given up.

use poker_rules::{Called, Ending, Event, HandOver, Rank, Stage};

use crate::support::{Game, cards, deck, seat, setup};

#[test]
fn when_all_but_one_folded_it_ends_and_nobody_shows() {
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    game.call(0).call(1).check(2).raise(1, 50).fold(2).fold(0);
    assert!(game.hand.is_over());
    assert_eq!(game.hand.choices(), None);
    assert!(
        !game
            .told()
            .iter()
            .any(|event| matches!(event, Event::Shown(_)))
    );
    // No more cards come.
    assert_eq!(game.table().board.len(), 3);
    let Stage::Over(Ending::Uncontested { won }) = game.table().stage else {
        panic!("{:?}", game.table().stage);
    };
    assert_eq!(
        (won.chips, won.shares[0].seat, won.shares[0].best),
        (30, seat(1), None)
    );
}

#[test]
fn all_who_are_still_in_show_from_the_left_of_the_dealer() {
    let own = ["Qs Qh", "As 4h", "9c 9d", "Kd 5s"];
    let board = "Qd 9h 9s 2c 3d";
    let mut game = Game::new(
        &setup(&[100, 100, 100, 100], 1, (5, 10)),
        &deck(&own, board),
    );
    // Left of seat 1 are 2 and 3, then 0, and seat 1 itself.
    game.raise(0, 100).fold(1).call(2).call(3);
    let Stage::Over(Ending::Showdown { shown, won }) = game.table().stage else {
        panic!("{:?}", game.table().stage);
    };
    let order: Vec<_> = shown
        .iter()
        .map(|shown| (shown.seat.number(), shown.cards))
        .collect();
    assert_eq!(
        order,
        [(2, cards(own[0])), (3, cards(own[1])), (0, cards(own[2]))]
    );
    assert_eq!(
        shown
            .iter()
            .map(|shown| shown.best.called)
            .collect::<Vec<_>>(),
        [
            Called::FullHouse {
                three: Rank::Queen,
                pair: Rank::Nine
            },
            Called::Pair(Rank::Nine),
            Called::Four(Rank::Nine),
        ]
    );
    assert_eq!(shown[0].best.cards, cards("Qd Qh Qs 9h 9s"));
    // What won is told with the pot.
    assert_eq!(won[0].shares[0].best, Some(shown[2].best));
}

#[test]
fn a_hand_given_up_gives_everybody_what_they_came_with() {
    let stacks = [500, 80, 700, 300];
    let mut game = Game::blind(&stacks, 0, (5, 10));
    let broken_off = |game: &Game| {
        let mut hand = game.hand.clone();
        let last = hand.break_off().unwrap();
        let game = Game { hand, last };
        assert_eq!(game.told(), [Event::BrokenOff]);
        assert_eq!(game.table().stage, Stage::Over(Ending::BrokenOff));
        assert_eq!(game.stacks(), stacks);
        assert!(game.table().pots.is_empty());
        assert!(game.table().seats.iter().all(|seat| seat.bet == 0));
    };
    broken_off(&game);
    // With folded chips, a side pot, and bets in front of the seats.
    game.raise(3, 100).call(0).call(1).fold(2);
    broken_off(&game);
    game.raise(3, 50);
    broken_off(&game);

    // A hand that is over stays as it ended.
    game.fold(0);
    let (stacks, before) = (game.stacks(), game.hand.clone());
    assert!(game.is_over());
    assert_eq!(game.hand.break_off(), Err(HandOver));
    assert!(game.hand == before);
    assert_eq!(game.stacks(), stacks);
}
