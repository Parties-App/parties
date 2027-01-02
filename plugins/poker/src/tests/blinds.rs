//! The blinds and how they grow.

use parties_plugin::server::Value;
use poker_rules::{Action, Raise, Stage};

use super::support::{Game, choice, number};
use crate::settings::{LAST_LEVEL, Settings};
use crate::table::PAUSE_MS;
use crate::talk::{Act, Blinds, Next};

const MINUTE_MS: u64 = 60_000;

fn big(game: &Game) -> u64 {
    game.state().terms.blinds.big
}

/// Plays hands until so much time has passed, each of them `long`. Who has
/// nothing left buys in.
fn play(game: &mut Game, ms: u64, long: u64) {
    let end = game.now() + ms;
    while game.now() < end {
        let left = end - game.now();
        if game.runs() {
            game.pass(left.min(long));
            game.fold();
        } else if let Next::Hand(time) = game.state().next {
            game.pass(left.min(time.end_ms - game.now()));
        } else {
            for member in [1, 2] {
                game.press(member, Act::BuyIn);
            }
        }
    }
}

/// Hands that are over at once.
fn play_for(game: &mut Game, ms: u64) {
    play(game, ms, 0);
}

#[test]
fn they_are_a_part_of_the_stack() {
    let blinds = |stack, depth: &str| {
        let game = Game::with(&[("stack", number(stack)), ("blinds", choice(depth))]);
        let Blinds { small, big } = game.state().terms.blinds;
        (small, big)
    };
    assert_eq!(blinds(2_000, "100"), (10, 20));
    assert_eq!(blinds(2_000, "200"), (5, 10));
    assert_eq!(blinds(2_000, "50"), (20, 40));
    assert_eq!(blinds(2_000, "20"), (50, 100));
    // The big one is twice the small one also where that does not divide.
    assert_eq!(blinds(500, "200"), (1, 2));
    assert_eq!(blinds(200, "200"), (1, 2));
}

/// The hands end at once here, so two hands are five seconds apart.
#[test]
fn they_grow_after_their_time_and_only_between_hands() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("10"))]);
    play_for(&mut game, 10 * MINUTE_MS - 3 * PAUSE_MS);
    assert_eq!(big(&game), 20);
    let growth = game.state().terms.growth.expect("they grow");
    assert_eq!(growth.to, Blinds { small: 20, big: 40 });
    // The first hand came after five seconds that counted as well.
    assert_eq!(growth.time.end_ms, game.now() + 2 * PAUSE_MS);
    while !game.runs() {
        game.next_hand();
    }
    // A hand that lasts over it keeps its own.
    for _ in 0..3 {
        game.pass(29_000);
        let call = game.state().hand.expect("a hand").seen.table;
        let bets: Vec<_> = call.seats.iter().map(|seat| seat.bet).collect();
        if bets[0] == bets[1] {
            game.check()
        } else {
            game.call()
        }
    }
    assert!(growth.time.end_ms < game.now());
    assert_eq!(big(&game), 20);
    game.fold();
    game.next_hand();
    assert_eq!(big(&game), 40);
    assert_eq!(game.state().hand.expect("a hand").seen.table.big_blind, 40);
}

#[test]
fn time_in_which_nobody_can_play_does_not_count() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("10"))]);
    play_for(&mut game, 5 * MINUTE_MS);
    while game.runs() {
        game.fold();
    }
    game.close(2);
    let growth = game.state().terms.growth.expect("they grow").time;
    assert_eq!(growth.paused_at_ms, Some(game.now()));
    let left = growth.end_ms - game.now();
    game.pass(4 * MINUTE_MS);
    game.open(2);
    let growth = game.state().terms.growth.expect("they grow").time;
    assert_eq!(
        (growth.paused_at_ms, growth.end_ms - game.now()),
        (None, left)
    );
    game.pass(PAUSE_MS);
    assert!(game.runs());
    assert_eq!(big(&game), 20);
}

#[test]
fn they_grow_one_step_a_hand_and_stay_at_the_last() {
    let mut game = Game::dealt(
        2,
        &[("blinds-grow", choice("10")), ("stack", number(1_000_000))],
    );
    let mut seen = vec![big(&game)];
    while game.session().level < LAST_LEVEL {
        play(&mut game, 35_000, 29_000);
        if seen.last() != Some(&big(&game)) {
            seen.push(big(&game));
        }
    }
    play(&mut game, 20 * MINUTE_MS, 29_000);
    assert_eq!(seen.last(), Some(&big(&game)));
    let times: Vec<_> = seen.iter().map(|big| big / 10_000).collect();
    assert_eq!(
        times,
        [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256]
    );
    assert_eq!(game.session().level, LAST_LEVEL);
    assert_eq!(game.state().terms.growth, None);
}

#[test]
fn when_they_no_longer_grow_they_are_those_of_the_settings_again() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("10"))]);
    play_for(&mut game, 11 * MINUTE_MS);
    assert_eq!(big(&game), 40);
    while !game.runs() {
        game.next_hand();
    }
    game.set(&[("blinds-grow", choice("off"))]);
    assert_eq!(big(&game), 40, "the hand that runs keeps its own");
    game.fold();
    assert_eq!((big(&game), game.state().terms.growth), (20, None));
    game.next_hand();
    assert_eq!(big(&game), 20);
}

/// Half an hour that nearly passed is no three steps of ten minutes.
#[test]
fn a_shorter_time_makes_one_step() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("30"))]);
    play_for(&mut game, 29 * MINUTE_MS);
    game.set(&[("blinds-grow", choice("10"))]);
    play_for(&mut game, 9 * MINUTE_MS);
    assert_eq!(big(&game), 40);
}

#[test]
fn a_setting_that_is_none_is_the_usual_one() {
    assert_eq!(Settings::read(|_| None), Settings::default());
    let odd = Settings::read(|key| {
        Some(match key {
            "stack" => number(0),
            "time-to-act" => Value::Number(f64::NAN),
            _ => Value::Text("13".to_owned()),
        })
    });
    let least = Settings {
        stack: 200,
        act_ms: 10_000,
        ..Settings::default()
    };
    assert_eq!(odd, least);
    let most = Settings::read(|_| Some(Value::Number(f64::INFINITY)));
    assert_eq!((most.stack, most.act_ms), (1_000_000, 120_000));
}

#[test]
fn a_new_game_begins_with_the_blinds_of_the_settings() {
    let settings = [
        ("blinds-grow", choice("10")),
        ("buy-in-again", Value::Toggle(false)),
    ];
    let mut game = Game::of(2, &settings);
    play_for(&mut game, 21 * MINUTE_MS);
    assert!(big(&game) > 20);
    // All of it each time, until one has everything.
    while game.state().next != Next::Game {
        if !game.runs() {
            game.next_hand();
        }
        while let Some(Stage::Next(choices)) = game.state().hand.map(|hand| hand.seen.table.stage) {
            game.play(match choices.raise {
                Raise::Between { most: to, .. } | Raise::AllIn { to } => Action::RaiseTo(to),
                Raise::No => Action::Call,
            });
        }
        game.rest();
    }
    game.press(1, Act::PlayAgain);
    assert_eq!(big(&game), 20);
    let growth = game.state().terms.growth.expect("they grow");
    assert_eq!(growth.to.big, 40);
    assert_eq!(growth.time.end_ms, game.now() + 10 * MINUTE_MS);
}

/// What was played beyond counts for the step after it.
#[test]
fn a_hand_that_lasts_over_two_steps_makes_one() {
    let long = [("blinds-grow", choice("10")), ("time-to-act", number(120))];
    let mut game = Game::dealt(3, &long);
    while game.runs() {
        game.pass(119_000);
        match game.state().hand.map(|hand| hand.seen.table.stage) {
            Some(Stage::Next(choices)) if choices.call == 0 => game.check(),
            _ => game.call(),
        }
    }
    let growth = game.state().terms.growth.expect("they grow");
    let hand_ms = 12 * 119_000;
    assert!(hand_ms > 20 * MINUTE_MS);
    assert_eq!(growth.time.end_ms, game.now(), "it is over");
    game.next_hand();
    assert_eq!(big(&game), 40);
    game.all_fold();
    game.next_hand();
    assert_eq!(big(&game), 40);
}
