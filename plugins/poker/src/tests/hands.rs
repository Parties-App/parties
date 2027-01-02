//! Turns, their time, and what is between two hands.

use poker_rules::{Ending, Event, Stage};

use super::support::{Game, deal_next, deck, number};
use crate::table::{EACH_POT_MS, EACH_STREET_MS, PAUSE_MS};
use crate::talk::Next;

const ACT_MS: u64 = 30_000;

/// How long it is until the next hand.
fn pause(game: &Game) -> u64 {
    match game.state().next {
        Next::Hand(time) => time.end_ms - game.now(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_next_hand_comes_five_seconds_after_the_last_and_shows_its_end_until_then() {
    let mut game = Game::dealt(2, &[]);
    game.fold();
    assert_eq!(pause(&game), PAUSE_MS);
    game.pass(PAUSE_MS - 1);
    assert!(game.state().is_over());
    game.pass(1);
    assert!(game.runs());
    assert_eq!(game.state().session.hands, 1);
}

/// The stacks 1,000, 2,000 and 2,990, all in before the flop: a main pot and a
/// side pot, and three times cards on the table at once.
#[test]
fn the_end_is_shown_for_longer_when_there_is_more_to_show() {
    let mut game = Game::of(1, &[("stack", number(1_000))]);
    game.set(&[("stack", number(2_000))]);
    game.sit(2, 1);
    game.set(&[("stack", number(3_000))]);
    game.sit(3, 2);
    let own = ["As Ah", "Ks Kh", "Qs Qh"];
    // From the left of the dealer: the seats 1, 2 and 0.
    deal_next([deck(&[own[1], own[2], own[0]], "2c 7d 9h Jc 3s")], 1);
    game.next_hand();
    game.raise(1_000);
    game.raise(2_000);
    game.call();
    let table = game.state().hand.expect("its end").seen.table;
    let Stage::Over(Ending::Showdown { won, .. }) = table.stage else {
        panic!("{table:?}");
    };
    assert_eq!(won.len(), 2);
    assert_eq!(pause(&game), PAUSE_MS + EACH_POT_MS + 3 * EACH_STREET_MS);
    assert_eq!(
        [1, 2, 3].map(|member| game.chips(member)),
        [3_000, 2_000, 1_000]
    );
}

/// Chips that somebody gets while the end of a hand is shown do not cut it
/// short, and nobody new has to wait for less than five seconds.
#[test]
fn who_buys_in_while_the_end_is_shown_waits_for_it_and_five_seconds() {
    let mut game = Game::of(1, &[]);
    game.sit(2, 1);
    deal_next([deck(&["As Ah", "7c 2d"], "Ks Kh Kd 9c 4s")], 5);
    game.next_hand();
    game.raise(2_000);
    game.call();
    assert_eq!(game.state().next, Next::Players);
    game.pass(1_000);
    game.press(1, crate::talk::Act::BuyIn);
    assert_eq!(pause(&game), PAUSE_MS + 3 * EACH_STREET_MS - 1_000);
    game.pass(pause(&game) - 1);
    assert!(game.state().is_over());
}

#[test]
fn whose_time_is_over_folds_or_checks_when_they_can() {
    let mut game = Game::dealt(3, &[]);
    let time = game.state().hand.expect("a hand").time;
    assert_eq!(
        (time.start_ms, time.end_ms),
        (game.now(), game.now() + ACT_MS)
    );
    game.pass(ACT_MS - 1);
    assert_eq!(game.next(), Some(1));
    game.pass(1);
    assert_eq!(game.next(), Some(2));
    assert_eq!(
        game.events(3)
            .iter()
            .filter(|event| matches!(event, Event::Folded(_)))
            .count(),
        1
    );
    game.call();
    // The big blind has nothing to call.
    assert_eq!(game.next(), Some(3));
    game.pass(ACT_MS);
    assert!(matches!(
        game.events(3)[..],
        [.., Event::Checked(_), _, _, _]
    ));
    assert_eq!(game.next(), Some(2));
}

#[test]
fn every_turn_has_its_whole_time() {
    let mut game = Game::dealt(3, &[]);
    for _ in 0..3 {
        game.pass(ACT_MS - 1);
        let left = game.state().hand.expect("a hand").time.end_ms - game.now();
        assert_eq!(left, 1);
        match game.next() {
            Some(3) => game.check(),
            _ => game.call(),
        }
    }
    assert!(game.runs());
}

#[test]
fn another_time_to_act_counts_from_the_next_hand() {
    let mut game = Game::dealt(2, &[]);
    game.set(&[("time-to-act", number(10))]);
    game.call();
    let time = |game: &Game| {
        let time = game.state().hand.expect("a hand").time;
        time.end_ms - time.start_ms
    };
    assert_eq!(time(&game), ACT_MS);
    game.fold();
    game.next_hand();
    assert_eq!(time(&game), 10_000);
}

#[test]
fn another_stack_counts_for_who_buys_in_afterwards() {
    let mut game = Game::of(2, &[]);
    game.set(&[("stack", number(5_000))]);
    game.sit(3, 2);
    assert_eq!(
        [1, 2, 3].map(|member| game.chips(member)),
        [2_000, 2_000, 5_000]
    );
    assert_eq!(game.state().terms.stack, 5_000);
}
