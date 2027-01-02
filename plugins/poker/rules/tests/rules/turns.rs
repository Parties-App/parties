//! Setting up, whose turn it is, what they may do, and when a street ends.

use poker_rules::{ActError, Action, Deck, Hand, MOST_CHIPS, Raise, Seat, SetupError, Street};

use crate::support::{Game, seat, setup};

#[test]
fn a_wrong_setup_is_an_error() {
    let start = |stacks: &[u64], dealer, blinds| {
        let deck = Deck::in_order(poker_rules::Card::ALL).unwrap();
        Hand::start(&setup(stacks, dealer, blinds), &deck).map(|_| ())
    };
    assert_eq!(start(&[100, 100], 0, (5, 10)), Ok(()));
    assert_eq!(start(&[100], 0, (5, 10)), Err(SetupError::TooFewPlayers));
    assert_eq!(start(&[], 0, (5, 10)), Err(SetupError::TooFewPlayers));
    assert_eq!(
        start(&[100, 0, 100], 1, (5, 10)),
        Err(SetupError::DealerNotPlaying)
    );
    assert_eq!(start(&[100, MOST_CHIPS], 0, (5, 10)), Ok(()));
    let too_many = Err(SetupError::TooManyChips(seat(1)));
    assert_eq!(start(&[100, MOST_CHIPS + 1], 0, (5, 10)), too_many);
    assert_eq!(start(&[100, u64::MAX], 0, (5, 10)), too_many);
    for blinds in [
        (0, 10),
        (10, 5),
        (0, 0),
        (5, MOST_CHIPS + 1),
        (u64::MAX, u64::MAX),
    ] {
        assert_eq!(
            start(&[100, 100], 0, blinds),
            Err(SetupError::WrongBlinds),
            "{blinds:?}"
        );
    }
    assert_eq!(start(&[100, 100], 0, (MOST_CHIPS, MOST_CHIPS)), Ok(()));

    let mut nothing = setup(&[100, 100, 100], 0, (5, 10));
    nothing.stacks[2] = Some(0);
    let deck = Deck::in_order(poker_rules::Card::ALL).unwrap();
    assert_eq!(
        Hand::start(&nothing, &deck).map(|_| ()),
        Err(SetupError::NoChips(seat(2)))
    );
}

#[test]
fn a_table_has_nine_seats_and_they_go_around() {
    assert_eq!(Seat::new(8).map(Seat::number), Some(8));
    assert_eq!(Seat::new(9), None);
    let around: Vec<_> = seat(6).leftwards().map(Seat::number).collect();
    assert_eq!(around, [7, 8, 0, 1, 2, 3, 4, 5, 6]);
}

/// Four players with seats free between them: the two left of the dealer post,
/// the one after them begins; on the flop the first left of the dealer.
#[test]
fn the_blinds_are_left_of_the_dealer() {
    let mut game = Game::blind(&[500, 0, 500, 0, 0, 500, 0, 500], 5, (5, 10));
    let bets: Vec<_> = game.table().seats.iter().map(|seat| seat.bet).collect();
    assert_eq!(bets, [10, 0, 0, 5]);
    assert_eq!(game.next().0, 2);
    game.call(2).call(5).call(7).check(0);
    assert_eq!((game.table().street, game.next().0), (Street::Flop, 7));
}

/// Between two the dealer posts the small blind, is first before the flop and
/// last after it.
#[test]
fn between_two_the_dealer_has_the_small_blind() {
    let mut game = Game::blind(&[500, 500], 1, (5, 10));
    assert_eq!(
        game.table()
            .seats
            .iter()
            .map(|seat| seat.bet)
            .collect::<Vec<_>>(),
        [10, 5]
    );
    assert_eq!(game.next().0, 1);
    game.call(1);
    assert_eq!(game.next().0, 0);
    game.check(0);
    assert_eq!((game.table().street, game.next().0), (Street::Flop, 0));
    game.check(0);
    assert_eq!(game.next().0, 1);
}

/// The big blind is asked though all only called, and may raise.
#[test]
fn the_big_blind_may_raise_when_all_called() {
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    game.call(0).call(1);
    assert_eq!(game.next().0, 2);
    assert_eq!(game.next().1, 0);
    assert_eq!(game.range(), (20, 500));
    game.raise(2, 30);
    assert_eq!((game.next().0, game.next().1), (0, 20));
}

/// By the big blind at first, then by the last raise.
#[test]
fn the_least_raise_is_the_last_one() {
    let mut game = Game::blind(&[5_000, 5_000, 5_000], 0, (5, 10));
    assert_eq!(game.range(), (20, 5_000));
    game.raise(0, 50);
    assert_eq!(game.next().1, 45);
    assert_eq!(game.range(), (90, 5_000));
    game.raise(1, 200);
    assert_eq!(game.range(), (350, 5_000));
    game.call(2).call(0);
    // A new street begins with the big blind again.
    assert_eq!(game.range(), (10, 4_800));
}

/// Half of what the pot is after a call, on top of the call.
#[test]
fn half_the_pot_is_reckoned_after_a_call() {
    let half = |game: &Game| match game.next().2 {
        Raise::Between { half_pot, .. } => half_pot,
        other => panic!("{other:?}"),
    };
    let mut game = Game::blind(&[5_000, 5_000, 5_000], 0, (5, 10));
    // (5 + 10 + 10 to call) / 2 is 12, above the 10.
    assert_eq!(half(&game), 22);
    game.call(0).call(1).check(2).raise(1, 100);
    // The pot of 30, the bet and the call are 230.
    assert_eq!(half(&game), 215);

    // Never less than the least raise, never more than all in.
    let mut game = Game::blind(&[5_000, 5_000], 0, (5, 10));
    game.call(0).check(1);
    assert_eq!(half(&game), 10);
    let mut game = Game::blind(&[5_000, 1_500, 5_000], 0, (5, 10));
    game.raise(0, 1_000).call(1).call(2);
    assert_eq!(half(&game), 500);
}

#[test]
fn what_is_not_allowed_is_an_error_and_changes_nothing() {
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    for action in [
        Action::Fold,
        Action::Check,
        Action::Call,
        Action::RaiseTo(20),
    ] {
        for other in [1, 2, 7] {
            assert_eq!(
                game.refused(other, action),
                ActError::NotNext { next: seat(0) }
            );
        }
    }
    assert_eq!(
        game.refused(0, Action::Check),
        ActError::CannotCheck { call: 10 }
    );
    let out_of_range = ActError::RaiseOutOfRange {
        least: 20,
        most: 500,
    };
    for to in [0, 10, 19, 501, u64::MAX] {
        assert_eq!(game.refused(0, Action::RaiseTo(to)), out_of_range, "{to}");
    }
    game.call(0).call(1);
    assert_eq!(game.refused(2, Action::Call), ActError::NothingToCall);
    game.fold(2).fold(1);
    assert!(game.is_over());
    assert_eq!(game.refused(0, Action::Fold), ActError::HandOver);
}

/// With less than a call one can call with all there is; with less than the
/// least raise one can raise all in only.
#[test]
fn short_stacks_go_all_in() {
    let mut game = Game::blind(&[150, 80, 500, 500], 3, (5, 10));
    game.raise(2, 100).call(3);
    assert_eq!(game.next(), (0, 95, Raise::AllIn { to: 150 }));
    let out_of_range = ActError::RaiseOutOfRange {
        least: 150,
        most: 150,
    };
    assert_eq!(game.refused(0, Action::RaiseTo(149)), out_of_range);
    assert_eq!(game.refused(0, Action::RaiseTo(151)), out_of_range);
    game.fold(0);
    assert_eq!(game.next(), (1, 70, Raise::No));
    assert_eq!(game.refused(1, Action::RaiseTo(80)), ActError::CannotRaise);
    game.call(1);
    assert_eq!(game.table().street, Street::Flop);

    // Exactly as much as the call is a call, and as the least raise all in.
    for (stack, raise) in [(100, Raise::No), (190, Raise::AllIn { to: 190 })] {
        let mut game = Game::blind(&[stack, 500, 500, 500], 3, (5, 10));
        game.raise(2, 100).call(3);
        assert_eq!(game.next(), (0, 95, raise));
    }
}

/// An all-in of less than a full raise: who has acted may only call, who has
/// not may raise, by the last full raise.
#[test]
fn a_short_all_in_does_not_open_the_betting_again() {
    // Blinds from 1 and 2; seat 3 raises by 90, seat 0 is all in with 40 more.
    let mut game = Game::blind(&[140, 1_000, 1_000, 1_000], 0, (5, 10));
    game.raise(3, 100).raise(0, 140);
    assert_eq!(game.next().0, 1);
    assert_eq!(game.range(), (230, 1_000));
    game.fold(1).call(2);
    assert_eq!(game.next(), (3, 40, Raise::No));
    assert_eq!(game.refused(3, Action::RaiseTo(230)), ActError::CannotRaise);
    assert_eq!(
        game.refused(3, Action::RaiseTo(1_000)),
        ActError::CannotRaise
    );
    game.call(3);
    assert_eq!(game.table().street, Street::Flop);
}

/// The same after a check: all in for less than the big blind opens nothing.
#[test]
fn a_bet_below_the_big_blind_does_not_open_the_betting_again() {
    let mut game = Game::blind(&[16, 500, 500], 0, (5, 10));
    game.call(0).call(1).check(2);
    game.check(1).check(2).raise(0, 6);
    assert_eq!(game.next(), (1, 6, Raise::No));
}

/// The rule of the Tournament Directors Association: short all-ins count
/// together, for each player from where they acted.
#[test]
fn short_all_ins_that_make_a_full_raise_open_the_betting_again() {
    // The blinds are 50 and 100. On the flop seat 1 bets 300; 500, 650 and 800
    // are all-ins by 200, 150 and 150.
    let mut game = Game::blind(&[5_000, 5_000, 600, 750, 900], 0, (50, 100));
    game.call(3).call(4).call(0).call(1).check(2);
    game.raise(1, 300).raise(2, 500).raise(3, 650).raise(4, 800);
    game.fold(0);
    assert_eq!((game.next().0, game.next().1), (1, 500));
    // Seat 0 has folded, so there is nobody to raise against.
    assert_eq!(game.next().2, Raise::No);

    let mut game = Game::blind(&[5_000, 5_000, 600, 750, 900], 0, (50, 100));
    game.call(3).call(4).call(0).call(1).check(2);
    game.raise(1, 300)
        .raise(2, 500)
        .raise(3, 650)
        .raise(4, 800)
        .call(0);
    // 500 is more than the 300 of the last full raise, which is still the least.
    assert_eq!((game.next().0, game.next().1), (1, 500));
    assert_eq!(game.range(), (1_100, 4_900));
}

/// Each player counts for themselves: for who called the first of the all-ins
/// the second alone is no full raise.
#[test]
fn what_was_called_already_does_not_count() {
    // Blinds 50 and 100 from seats 1 and 2. Seat 3 calls 100, seat 4 is all in
    // with 150, seat 5 calls it, seat 0 is all in with 200.
    let mut game = Game::blind(&[200, 2_000, 2_000, 2_000, 150, 2_000], 0, (50, 100));
    game.call(3)
        .raise(4, 150)
        .call(5)
        .raise(0, 200)
        .fold(1)
        .fold(2);
    // 100 more since seat 3 called.
    assert_eq!((game.next().0, game.next().1), (3, 100));
    assert_eq!(game.range(), (300, 2_000));
    game.call(3);
    // 50 more since seat 5 did.
    assert_eq!(game.next(), (5, 50, Raise::No));
}

/// Who posts a blind has not acted by that.
#[test]
fn a_short_all_in_leaves_the_raise_to_the_blinds() {
    let mut game = Game::blind(&[15, 500, 500], 0, (5, 10));
    game.raise(0, 15);
    assert_eq!(game.range(), (25, 500));
    game.call(1);
    assert_eq!(game.range(), (25, 500));
}

#[test]
fn a_big_blind_that_is_short_is_called_in_full() {
    let mut game = Game::blind(&[500, 500, 3], 0, (5, 10));
    assert_eq!((game.next().0, game.next().1), (0, 10));
    assert_eq!(game.range(), (20, 500));
    game.call(0);
    assert_eq!((game.next().0, game.next().1), (1, 5));
    // Nobody is left who could bet against seat 1 but all-in players: then
    // what lies there is enough.
    let mut game = Game::blind(&[500, 7], 0, (5, 10));
    assert_eq!(game.next(), (0, 2, Raise::No));
    assert!(game.call(0).is_over());
}

/// All in by the blind, and nobody has anything left to decide.
#[test]
fn blinds_larger_than_the_stacks_end_the_hand_at_once() {
    for stacks in [[3, 500], [500, 3], [3, 4], [5, 5]] {
        let game = Game::blind(&stacks, 0, (5, 10));
        assert!(game.is_over(), "{stacks:?}");
        assert_eq!(game.table().board.len(), 5);
    }
    // The dealer has posted 5 of the 7 that lie there.
    assert!(!Game::blind(&[500, 7], 0, (5, 10)).is_over());
}

#[test]
fn nobody_raises_against_players_who_are_all_in() {
    let mut game = Game::blind(&[100, 500, 500], 0, (5, 10));
    game.raise(0, 100).fold(1);
    assert_eq!(game.next(), (2, 90, Raise::No));
}

#[test]
fn the_streets_follow_when_all_have_answered() {
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    game.call(0).call(1);
    assert_eq!(game.table().street, Street::BeforeFlop);
    game.check(2);
    for (street, cards) in [(Street::Flop, 3), (Street::Turn, 4), (Street::River, 5)] {
        assert_eq!(
            (game.table().street, game.table().board.len()),
            (street, cards)
        );
        // A bet has to be answered by who checked before it.
        game.check(1).raise(2, 50).call(0);
        assert_eq!(game.table().street, street);
        game.call(1);
    }
    assert!(game.is_over());
}

/// Two are all in and one is not: nobody is asked again.
#[test]
fn the_rest_is_dealt_when_one_at_most_can_bet() {
    let mut game = Game::blind(&[100, 200, 500], 0, (5, 10));
    game.raise(0, 100).raise(1, 200);
    assert!(!game.is_over());
    game.call(2);
    assert!(game.is_over());
    assert_eq!(game.table().board.len(), 5);

    // With two who can, they go on beside who is all in.
    let mut game = Game::blind(&[100, 200, 500], 0, (5, 10));
    game.raise(0, 100).call(1).call(2);
    assert_eq!((game.table().street, game.next().0), (Street::Flop, 1));
}

#[test]
fn the_largest_amounts_are_reckoned_exactly() {
    let mut game = Game::blind(&[MOST_CHIPS; 9], 0, (MOST_CHIPS / 2, MOST_CHIPS));
    for number in [3, 4, 5, 6, 7, 8, 0, 1] {
        game.call(number);
    }
    assert!(game.is_over());
    assert_eq!(game.stacks().iter().sum::<u64>(), 9 * MOST_CHIPS);
}
