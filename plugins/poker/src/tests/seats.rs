//! Who sits where, with how much.

use parties_plugin::server::Value;
use poker_rules::{Action, Stage, Viewer};

use super::support::{Game, deal_next, deck, in_the_hand, number, seat};
use crate::session::MAX_PEOPLE;
use crate::table::{PAUSE_MS, SEAT_KEPT_MS};
use crate::talk::{Act, Next};

#[test]
fn two_who_sit_have_their_first_hand_after_five_seconds() {
    let mut game = Game::of(1, &[]);
    assert_eq!(game.state().next, Next::Players);
    game.pass(60_000);
    assert!(!game.runs(), "nobody plays alone");
    game.sit(2, 4);
    let Next::Hand(time) = game.state().next else {
        panic!("{:?}", game.state().next);
    };
    assert_eq!(time.end_ms, game.now() + PAUSE_MS);
    game.pass(PAUSE_MS - 1);
    assert!(!game.runs());
    game.pass(1);
    assert!(game.runs());
    assert_eq!(game.state().next, Next::Turn);
}

#[test]
fn a_third_who_sits_down_meanwhile_plays_and_keeps_nobody_waiting() {
    let mut game = Game::of(2, &[]);
    game.pass(PAUSE_MS - 1);
    game.sit(3, 7);
    game.pass(1);
    assert_eq!(game.state().players(), [1, 2, 3]);
}

#[test]
fn nine_sit_and_the_tenth_watches() {
    let mut game = Game::of(9, &[]);
    let watcher = game.open(10);
    for number in 0..9 {
        game.press(10, Act::SitDown(seat(number)));
    }
    assert_eq!(game.sitting(10), None);
    assert!(!game.pages[&watcher].last().you.sit_down);
    game.pass(PAUSE_MS);
    assert_eq!(game.state().players().len(), 9);
    let view = game
        .page(10)
        .last()
        .hand
        .as_ref()
        .expect("a hand")
        .seen
        .viewer;
    assert_eq!(view, Viewer::Watcher);
}

#[test]
fn nobody_takes_the_seat_of_somebody_or_a_second_one() {
    let mut game = Game::of(1, &[]);
    game.open(2);
    game.press(2, Act::SitDown(seat(0)));
    assert_eq!(game.sitting(2), None);
    assert_eq!(game.state().session.people.len(), 1, "and it costs nothing");
    game.press(2, Act::SitDown(seat(1)));
    game.press(2, Act::SitDown(seat(2)));
    assert_eq!(game.sitting(2).expect("they sit").seat, seat(1));
    assert!(!game.page(2).last().you.sit_down);
}

#[test]
fn who_comes_in_the_middle_of_a_hand_plays_the_next() {
    let mut game = Game::dealt(2, &[]);
    game.sit(3, 2);
    assert_eq!(game.state().players(), [1, 2]);
    assert_eq!(game.chips(3), 2_000);
    game.fold();
    game.next_hand();
    assert_eq!(game.state().players(), [1, 2, 3]);
}

#[test]
fn what_somebody_left_with_is_theirs_when_they_sit_down_again() {
    let mut game = Game::dealt(3, &[]);
    game.all_fold();
    // The seats 1 and 2 had the blinds, 10 and 20.
    assert_eq!(
        [1, 2, 3].map(|member| game.chips(member)),
        [2_000, 1_990, 2_010]
    );
    game.press(2, Act::Leave);
    assert_eq!(game.sitting(2), None);
    assert_eq!(game.balance(2), -10, "they stay in the list");
    game.set(&[("stack", number(5_000))]);
    game.sit(2, 8);
    assert_eq!(game.chips(2), 1_990);
    let people = game.state().session.people;
    assert_eq!(people[1].buy_ins, 1);
}

/// Plays the hand that runs so that the seat 0, who deals, loses everything to
/// the seat 1.
fn lose_everything(game: &mut Game) {
    game.raise(2_000);
    game.call();
}

fn about_to_lose(settings: &[(&str, Value)]) -> Game {
    deal_next([deck(&["As Ah", "7c 2d"], "Ks Kh Kd 9c 4s")], 5);
    Game::dealt(2, settings)
}

#[test]
fn who_lost_everything_buys_in_again_and_the_balance_counts_it() {
    let mut game = about_to_lose(&[]);
    assert!(!game.state_of(1).you.buy_in);
    lose_everything(&mut game);
    assert_eq!((game.chips(1), game.chips(2)), (0, 4_000));
    assert!(game.page(1).last().you.buy_in);
    assert!(!game.page(2).last().you.buy_in);
    assert_eq!((game.balance(1), game.balance(2)), (-2_000, 2_000));
    game.pass(60_000);
    assert_eq!(game.state().next, Next::Players, "one alone cannot play");

    game.press(1, Act::BuyIn);
    assert_eq!(game.chips(1), 2_000);
    assert_eq!((game.balance(1), game.balance(2)), (-2_000, 2_000));
    assert_eq!(game.state().session.people[0].buy_ins, 2);
    game.pass(PAUSE_MS);
    assert!(game.runs());
}

#[test]
fn nobody_buys_in_who_has_chips_or_has_bet_them_all() {
    let mut game = about_to_lose(&[]);
    game.press(2, Act::BuyIn);
    game.raise(2_000);
    assert_eq!(game.chips(1), 0, "all of them are bet");
    game.press(1, Act::BuyIn);
    assert_eq!(in_the_hand(&game.state()), 4_000);
    assert_eq!(game.session().people[0].bought_in, 2_000);
}

#[test]
fn who_left_with_nothing_buys_in_by_sitting_down() {
    let mut game = about_to_lose(&[]);
    lose_everything(&mut game);
    game.press(1, Act::Leave);
    game.sit(1, 5);
    assert_eq!((game.chips(1), game.balance(1)), (2_000, -2_000));
}

#[test]
fn without_a_second_buy_in_they_play_again_when_one_has_everything() {
    let once = [("buy-in-again", Value::Toggle(false))];
    let mut game = about_to_lose(&once);
    assert!(!game.state_of(2).you.play_again);
    game.open(3);
    lose_everything(&mut game);
    assert_eq!(game.state().next, Next::Game);
    for member in [1, 2] {
        assert!(game.page(member).last().you.play_again);
        assert!(!game.page(member).last().you.buy_in);
    }
    game.press(1, Act::BuyIn);
    assert_eq!(game.chips(1), 0);
    // Whoever lost may get up and sit down again, and has nothing still.
    game.press(1, Act::Leave);
    game.sit(1, 0);
    assert_eq!((game.chips(1), game.state().next), (0, Next::Game));
    // Who watches may not press it.
    assert!(!game.page(3).last().you.play_again);
    game.press(3, Act::PlayAgain);
    assert_eq!(game.state().next, Next::Game);

    game.press(1, Act::PlayAgain);
    assert_eq!((game.chips(1), game.chips(2)), (2_000, 2_000));
    assert_eq!((game.balance(1), game.balance(2)), (-2_000, 2_000));
    game.next_hand();
    game.fold();
    assert_eq!((game.chips(1) + game.chips(2)), 4_000);
    assert_eq!((game.balance(1) + game.balance(2)), 0);
}

/// Without this nobody new could come to a table where somebody has won.
#[test]
fn somebody_new_plays_on_against_who_has_won() {
    let mut game = about_to_lose(&[("buy-in-again", Value::Toggle(false))]);
    lose_everything(&mut game);
    game.sit(3, 6);
    game.next_hand();
    assert_eq!(game.state().players(), [2, 3]);
    assert!(!game.state_of(1).you.play_again);
}

#[test]
fn who_leaves_in_the_middle_folds_when_it_is_their_turn_and_keeps_the_rest() {
    let mut game = Game::dealt(3, &[]);
    // The seat 0 is next, and the big blind leaves.
    game.press(3, Act::Leave);
    let sitting = game.sitting(3).expect("until the hand is over");
    assert!(sitting.leaves);
    assert!(!game.page(3).last().you.sit_down);
    game.call();
    assert_eq!(game.next(), Some(2));
    game.call();
    // Theirs was the next turn, and they could have checked.
    let table = game.state().hand.expect("a hand").seen.table;
    assert!(table.seats[2].folded);
    assert_eq!(game.next(), Some(2));
    game.fold();
    assert_eq!(game.sitting(3), None);
    assert_eq!(game.balance(3), -20);
    game.next_hand();
    assert_eq!(game.state().players(), [1, 2]);
}

#[test]
fn who_leaves_in_their_turn_folds_at_once() {
    let mut game = Game::dealt(3, &[]);
    game.press(1, Act::Leave);
    assert_eq!(game.next(), Some(2));
    assert!(game.sitting(1).expect("until the hand is over").leaves);
}

#[test]
fn who_leaves_can_win_until_it_is_their_turn() {
    let mut game = Game::dealt(2, &[]);
    game.press(2, Act::Leave);
    game.fold();
    assert_eq!(game.sitting(2), None);
    assert_eq!(game.balance(2), 10);
    game.pass(60_000);
    assert_eq!(game.state().next, Next::Players);
}

#[test]
fn who_folded_and_leaves_has_the_seat_until_the_hand_is_over() {
    let mut game = Game::dealt(3, &[]);
    game.fold();
    game.press(1, Act::Leave);
    game.sit(4, 0);
    assert_eq!(game.sitting(4), None);
    game.fold();
    game.sit(4, 0);
    assert_eq!(game.sitting(4).expect("it is free").seat, seat(0));
}

/// The seat is free as soon as the hand is over, and its end is still shown.
#[test]
fn who_takes_the_seat_of_a_player_does_not_see_their_cards() {
    let mut game = Game::dealt(3, &[]);
    game.press(1, Act::Leave);
    game.fold();
    game.sit(4, 0);
    let hand = game.page(4).last().hand.clone().expect("the end is shown");
    assert_eq!(
        (hand.seen.viewer, hand.seen.table.own),
        (Viewer::Watcher, None)
    );
    assert_eq!(hand.players[0].member, 1);
    // Who left has seen them, and still does.
    let hand = game.page(1).last().hand.clone().expect("the end is shown");
    assert!(hand.seen.table.own.is_some());
}

#[test]
fn the_dealer_moves_to_the_next_who_plays() {
    let mut game = Game::new();
    for (member, number) in [(1, 1), (2, 4), (3, 7)] {
        game.sit(member, number);
    }
    let mut dealers = Vec::new();
    for _ in 0..4 {
        game.next_hand();
        dealers.push(
            game.state()
                .hand
                .expect("a hand")
                .seen
                .table
                .dealer
                .number(),
        );
        game.all_fold();
    }
    game.press(2, Act::Leave);
    game.next_hand();
    dealers.push(
        game.state()
            .hand
            .expect("a hand")
            .seen
            .table
            .dealer
            .number(),
    );
    assert_eq!(dealers, [1, 4, 7, 1, 7]);
}

#[test]
fn a_session_counts_so_many_people_and_who_was_in_it_still_sits_down() {
    let mut game = Game::new();
    for member in 1..=MAX_PEOPLE as u64 {
        game.sit(member, 0);
        game.press(member, Act::Leave);
        game.close(member);
    }
    let one_more = MAX_PEOPLE as u64 + 1;
    game.sit(one_more, 0);
    assert_eq!(game.sitting(one_more), None);
    assert!(!game.page(one_more).last().you.sit_down);
    assert_eq!(game.state().session.people.len(), MAX_PEOPLE);
    game.sit(1, 0);
    assert!(game.sitting(1).is_some());
}

/// Nobody is asked when all of them are all in, and all is shared.
#[test]
fn a_hand_ends_with_all_chips_where_they_belong() {
    let mut game = Game::dealt(4, &[]);
    game.raise(700);
    game.fold();
    game.play(Action::RaiseTo(2_000));
    game.fold();
    game.call();
    let state = game.state();
    let Stage::Over(_) = state.hand.as_ref().expect("its end").seen.table.stage else {
        panic!("{state:?}");
    };
    let chips: u64 = state.seats.iter().map(|sitting| sitting.chips).sum();
    assert_eq!(chips, 8_000);
}

/// Three at the table, of whom the first lost everything to the second in the
/// first hand.
fn first_is_out(settings: &[(&str, Value)]) -> Game {
    // From the left of the dealer: the seats 1, 2 and 0.
    let own = ["As Ah", "3c 4d", "7c 2d"];
    deal_next([deck(&own, "Ks Kh Kd 9c 4s")], 5);
    let mut game = Game::dealt(3, settings);
    assert_eq!(game.next(), Some(1));
    game.raise(2_000);
    game.call();
    game.fold();
    assert_eq!((game.chips(1), game.chips(2)), (0, 4_020));
    game
}

/// Hands that are over at once, for so long.
fn play_for(game: &mut Game, ms: u64) {
    let end = game.now() + ms;
    while game.now() < end {
        game.all_fold();
        game.pass(PAUSE_MS.min(end - game.now()));
    }
}

#[test]
fn who_has_no_chips_watches_after_five_minutes_of_play() {
    for again in [true, false] {
        let mut game = first_is_out(&[("buy-in-again", Value::Toggle(again))]);
        let out = game.sitting(1).expect("they sit").out.expect("no chips");
        assert_eq!(out.end_ms, game.now() + SEAT_KEPT_MS);
        play_for(&mut game, 2 * 60_000);

        // Nobody can play for a while, and that does not count.
        game.all_fold();
        game.close(3);
        let out = game.sitting(1).expect("they sit").out.expect("no chips");
        assert_eq!(out.paused_at_ms, Some(game.now()));
        let left = out.end_ms - game.now();
        game.pass(4 * 60_000);
        game.open(3);
        let out = game.sitting(1).expect("they sit").out.expect("no chips");
        assert_eq!((out.paused_at_ms, out.end_ms), (None, game.now() + left));

        play_for(&mut game, left - 1);
        assert!(game.sitting(1).is_some());
        game.pass(1);
        assert_eq!(game.sitting(1), None, "a page that is open holds no seat");
        // With a second buy-in they can come back, and without one watch.
        assert_eq!(game.page(1).last().you.sit_down, again);
        game.sit(1, 0);
        assert_eq!(game.sitting(1).is_some(), again);
    }
}

#[test]
fn who_buys_in_has_the_seat_again_for_as_long_as_they_are_there() {
    let mut game = first_is_out(&[]);
    play_for(&mut game, SEAT_KEPT_MS - 1);
    game.press(1, Act::BuyIn);
    assert_eq!(game.sitting(1).expect("they sit").out, None);
    play_for(&mut game, 60_000);
    assert!(game.sitting(1).is_some());

    // And who loses those chips too has five minutes again.
    for _ in 0..200 {
        game.all_fold();
        game.rest();
        game.all_in();
        if game.chips(1) == 0 {
            let out = game.sitting(1).expect("they sit").out.expect("no chips");
            assert_eq!(out.end_ms - out.start_ms, SEAT_KEPT_MS);
            let now = out.paused_at_ms.unwrap_or(game.now());
            assert_eq!(out.start_ms, now);
            return;
        }
        for member in [2, 3] {
            game.press(member, Act::BuyIn);
        }
    }
    panic!("they never lose");
}

/// They wait for somebody to press it, however long that takes.
#[test]
fn nobody_loses_the_seat_while_play_again_is_waited_for() {
    let mut game = about_to_lose(&[("buy-in-again", Value::Toggle(false))]);
    lose_everything(&mut game);
    assert_eq!(game.state().next, Next::Game);
    game.pass(24 * 60 * 60_000);
    assert!(game.sitting(1).is_some());
    game.press(1, Act::PlayAgain);
    assert_eq!(game.chips(1), 2_000);
}

/// Somebody who left has chips too. They do not keep the others from a new
/// game, and begin it as everybody does when they come back.
#[test]
fn play_again_begins_a_new_game_for_the_whole_session() {
    let mut game = first_is_out(&[("buy-in-again", Value::Toggle(false))]);
    game.close(2);
    game.pass(SEAT_KEPT_MS);
    assert_eq!(game.sitting(2), None);
    assert_eq!(game.state().next, Next::Game);
    game.press(1, Act::PlayAgain);
    assert_eq!((game.chips(1), game.chips(3)), (2_000, 2_000));
    assert_eq!(game.balance(2), 2_020);

    game.sit(2, 7);
    assert_eq!(game.chips(2), 2_000, "what they won is put aside");
    let balances = [1, 2, 3].map(|member| game.balance(member));
    assert_eq!(balances, [-2_000, 2_020, -20]);
    let people = game.state().session.people;
    let buy_ins: Vec<_> = people.iter().map(|one| one.buy_ins).collect();
    assert_eq!(buy_ins, [2, 2, 2]);
    // It was their first of this game, and there is no second.
    assert!(!game.state_of(2).you.buy_in);
    game.next_hand();
    assert_eq!(game.state().players(), [1, 3, 2]);
}

#[test]
fn who_played_no_hand_with_a_stack_keeps_it_in_a_new_game() {
    for stack in [2_000, 500] {
        let mut game = about_to_lose(&[("buy-in-again", Value::Toggle(false))]);
        lose_everything(&mut game);
        game.press(2, Act::Leave);
        game.sit(3, 4);
        assert_eq!(game.state().next, Next::Game);
        game.set(&[("stack", number(stack))]);
        game.press(1, Act::PlayAgain);
        assert_eq!((game.chips(1), game.chips(3)), (stack, stack));
        let people = game.state().session.people;
        let third = people.iter().find(|one| one.member == 3).expect("they sit");
        // Another stack than that of the others is none to begin with.
        let buy_ins = if stack == 2_000 { 1 } else { 2 };
        assert_eq!((third.chips, third.buy_ins), (0, buy_ins));
    }
}
