//! Somebody is not there.

use super::support::{Game, number, seat};
use crate::table::{PAUSE_MS, SEAT_KEPT_MS};
use crate::talk::{Act, Next};

const ACT_MS: u64 = 30_000;

fn is_away(game: &Game, member: u64) -> bool {
    game.sitting(member).expect("they sit").away.is_some()
}

#[test]
fn who_has_no_page_open_is_dealt_no_hand_and_pays_no_blinds() {
    let mut game = Game::of(3, &[]);
    game.close(3);
    let away = game.sitting(3).expect("the seat is kept").away;
    let away = away.expect("they are away");
    assert!(!away.has_page);
    let away = away.kept;
    assert_eq!(
        (away.start_ms, away.end_ms),
        (game.now(), game.now() + SEAT_KEPT_MS)
    );
    for _ in 0..3 {
        game.next_hand();
        assert_eq!(game.state().players(), [1, 2]);
        game.all_fold();
    }
    assert_eq!(game.chips(3), 2_000);
    game.open(3);
    assert!(!is_away(&game, 3));
    game.next_hand();
    assert_eq!(game.state().players(), [1, 2, 3]);
}

#[test]
fn their_seat_is_kept_for_five_minutes_and_their_chips_for_the_session() {
    let mut game = Game::dealt(2, &[]);
    game.fold();
    game.close(1);
    game.pass(SEAT_KEPT_MS - 1);
    assert_eq!(game.sitting(1).expect("still theirs").seat, seat(0));
    game.pass(1);
    assert_eq!(game.sitting(1), None);
    assert_eq!(game.balance(1), -10);
    game.sit(1, 3);
    assert_eq!(game.chips(1), 1_990);
}

#[test]
fn in_a_hand_who_lost_the_connection_has_the_time_to_act() {
    let mut game = Game::dealt(3, &[]);
    game.close(1);
    assert_eq!(game.next(), Some(1));
    game.pass(ACT_MS - 1);
    assert_eq!(game.next(), Some(1));
    // Back in time, they play on.
    game.open(1);
    game.call();
    assert_eq!(game.next(), Some(2));
}

/// The hand lasts longer than five minutes, and it is the turn of the other
/// when they are over.
#[test]
fn whose_five_minutes_end_in_a_hand_leaves_as_others_do() {
    let mut game = Game::dealt(2, &[("time-to-act", number(120))]);
    game.close(2);
    let end = game.now() + SEAT_KEPT_MS;
    game.pass(1_000);
    game.call();
    // Twice their time, before the flop and after it.
    game.pass(240_000);
    assert_eq!(game.next(), Some(1));
    game.pass(end - game.now() - 1);
    assert!(!game.sitting(2).expect("still theirs").leaves);
    game.pass(1);
    assert!(game.sitting(2).expect("the hand runs").leaves);
    // A page does not give them back what they left.
    game.open(2);
    assert!(game.sitting(2).expect("the hand runs").leaves);
    game.check();
    assert!(!game.runs());
    assert_eq!(game.sitting(2), None);
}

#[test]
fn two_turns_missed_in_a_row_are_away() {
    let mut game = Game::dealt(2, &[]);
    game.pass(ACT_MS);
    assert!(!is_away(&game, 1), "one is not enough");
    game.next_hand();
    // The seat 1 deals now, and the seat 0 is the second to act.
    game.call();
    game.pass(ACT_MS);
    let away = game.sitting(1).expect("they sit").away;
    assert!(away.expect("they are away").has_page);
    // The hand goes on with them all the same, and they have their time.
    assert_eq!(game.next(), Some(1));
    game.pass(ACT_MS);
    game.fold();
    assert_eq!(game.state().next, Next::Players);
    game.pass(SEAT_KEPT_MS);
    assert_eq!(game.sitting(1), None, "a page that is open holds no seat");
}

#[test]
fn a_turn_that_was_taken_between_two_missed_ones_counts() {
    let mut game = Game::dealt(2, &[]);
    for _ in 0..4 {
        game.pass(ACT_MS);
        assert!(!is_away(&game, 1));
        game.next_hand();
        game.call();
        game.check();
        game.fold();
        game.next_hand();
        assert_eq!(game.next(), Some(1));
    }
}

#[test]
fn anything_they_press_brings_them_back() {
    for act in [
        Act::Back,
        Act::BuyIn,
        Act::SitDown(seat(8)),
        Act::Play(poker_rules::Action::Fold),
    ] {
        let mut game = Game::dealt(2, &[]);
        game.pass(ACT_MS);
        game.next_hand();
        game.call();
        game.pass(2 * ACT_MS);
        game.fold();
        assert!(is_away(&game, 1));
        // For a hand of long ago, as a page that hung sends it.
        let page = game.pages_of(1)[0];
        let old = game.pages[&page].told[0].turn;
        game.press_at(page, old, act);
        assert!(!is_away(&game, 1), "{act:?}");
        game.pass(PAUSE_MS);
        assert!(game.runs(), "{act:?}");
    }
}

#[test]
fn a_page_that_is_opened_brings_them_back_beside_another_one() {
    let mut game = Game::dealt(2, &[]);
    game.pass(ACT_MS);
    game.next_hand();
    game.call();
    game.pass(ACT_MS);
    assert!(is_away(&game, 1));
    game.open(1);
    assert!(!is_away(&game, 1));
}

#[test]
fn with_two_devices_one_is_there_as_long_as_one_page_is() {
    let mut game = Game::of(2, &[]);
    let first = game.pages_of(1)[0];
    let second = game.open(1);
    game.close_page(first);
    assert!(!is_away(&game, 1));
    game.pass(PAUSE_MS);
    assert!(game.runs());
    game.close_page(second);
    assert!(is_away(&game, 1));
}

#[test]
fn a_hand_that_waits_to_start_is_called_off_when_only_one_is_there() {
    let mut game = Game::of(2, &[]);
    game.pass(PAUSE_MS - 1);
    game.close(2);
    assert_eq!(game.state().next, Next::Players);
    game.pass(60_000);
    assert!(!game.runs());
    game.open(2);
    game.pass(PAUSE_MS - 1);
    assert!(!game.runs(), "it begins to count anew");
    game.pass(1);
    assert!(game.runs());
}

/// Else somebody who only ever says that they are here would have everybody
/// wait for the whole of their time in every hand.
#[test]
fn who_comes_back_and_lets_one_more_turn_pass_is_away_again() {
    for by_a_page in [false, true] {
        let mut game = Game::dealt(2, &[]);
        game.pass(ACT_MS);
        game.next_hand();
        game.call();
        game.pass(ACT_MS);
        assert!(is_away(&game, 1));
        match by_a_page {
            true => drop(game.open(1)),
            false => game.press(1, Act::Back),
        }
        assert!(!is_away(&game, 1));
        game.pass(ACT_MS);
        assert!(is_away(&game, 1), "one is enough now");

        // A turn of their own, and it takes two again.
        game.press(1, Act::Back);
        game.check();
        game.fold();
        game.next_hand();
        game.pass(ACT_MS);
        assert!(!is_away(&game, 1));
    }
}

/// What is not allowed is no turn they took.
#[test]
fn a_wrong_action_in_ones_turn_does_not_count_as_one() {
    let mut game = Game::dealt(2, &[]);
    game.pass(ACT_MS);
    game.next_hand();
    game.call();
    assert_eq!(game.next(), Some(1));
    game.play(poker_rules::Action::RaiseTo(1));
    game.pass(ACT_MS);
    assert!(is_away(&game, 1));
}
