//! The blinds and how they grow.

use parties_plugin::server::Value;
use poker_rules::{Deck, Stage};

use super::support::{Game, Random, choice, number, seat};
use crate::session::{Person, Place, Session};
use crate::settings::{LAST_LEVEL, Settings};
use crate::table::{PAUSE_MS, TELL_EACH_MS, Table};
use crate::talk::{Act, Blinds, Next, Press};

const MINUTE_MS: u64 = 60_000;

fn big(game: &Game) -> u64 {
    game.state().terms.blinds.big
}

/// When they grow next.
fn moment(game: &Game) -> u64 {
    let growth = game.state().terms.growth.expect("they grow");
    growth.time.end_ms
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
        game.all_in();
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
    let began = game.now() - PAUSE_MS;
    while game.runs() {
        game.pass(119_000);
        match game.state().hand.map(|hand| hand.seen.table.stage) {
            Some(Stage::Next(choices)) if choices.call == 0 => game.check(),
            _ => game.call(),
        }
    }
    assert!(game.now() > began + 20 * MINUTE_MS);
    // And the time of the third began when the second would have been over.
    let end_ms = began + 30 * MINUTE_MS;
    assert_eq!(moment(&game), end_ms);
    game.next_hand();
    assert_eq!(moment(&game), end_ms);
    assert_eq!(big(&game), 40);
    game.all_fold();
    game.next_hand();
    assert_eq!(big(&game), 40);
}

/// States are told when somebody came or went, when a message was none, and
/// when a disk took its time. All of them name the same moment.
#[test]
fn every_state_of_a_hand_names_the_same_moment() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("10"))]);
    let end_ms = game.now() - PAUSE_MS + 10 * MINUTE_MS;
    game.pass(100);
    for member in 3..6 {
        game.open(member);
        game.pass(400);
    }
    game.pass(TELL_EACH_MS);
    game.pass(20_000);
    let page = game.pages_of(1)[0];
    game.server.say_bytes(page, &[0xFF; 9]);
    let told = game.server.told(page);
    assert_eq!(told.len(), 1);
    let all = game.pages.values().flat_map(|page| &page.told);
    let all: Vec<_> = all
        .chain(&told)
        .filter(|state| state.hand.is_some())
        .collect();
    assert!(all.len() > 8, "{}", all.len());
    for state in all {
        let growth = state.terms.growth.as_ref().expect("they grow");
        assert_eq!(growth.time.end_ms, end_ms);
    }
}

/// The server part hears of something, keeps it, and then tells it: on a slow
/// disk that is later.
#[test]
fn a_slow_disk_moves_no_moment() {
    let now = 1_790_000_000_000;
    let settings = Settings {
        growth_ms: Some(10 * MINUTE_MS),
        ..Settings::default()
    };
    let mut table = Table::new(Session::new(now), settings, now);
    for member in [1, 2, 3] {
        table.opened(member, member, now);
        let press = Press {
            seen: table.telling().to(member).turn,
            stack: 2_000,
            act: Act::SitDown(seat(member as u8)),
        };
        table.press(member, press, now);
    }
    table.take_unsaved().expect("they sat down");
    let late = now + 3_000;
    assert!(table.is_news_due(late));
    let end = |table: &Table| {
        let growth = table.telling().to(1).terms.growth;
        growth.expect("they grow").time.end_ms
    };
    assert_eq!(end(&table), now + 10 * MINUTE_MS);
    table.told(late);
    // Nor does an alarm in which nothing happened but that it was told.
    table
        .wake(late, || unreachable!("no hand yet"))
        .expect("nothing is dealt");
    assert_eq!(end(&table), now + 10 * MINUTE_MS);
}

/// Between two hands the page shows what the next one costs.
#[test]
fn between_two_hands_the_blinds_are_those_of_the_next() {
    let mut game = Game::dealt(2, &[("blinds-grow", choice("10"))]);
    let began = game.now() - PAUSE_MS;
    // It is over three seconds into the pause.
    let end = began + 10 * MINUTE_MS - 3_000;
    while game.now() < end {
        if game.runs() {
            game.pass((end - game.now()).min(20_000));
            game.fold();
        } else if end - game.now() > PAUSE_MS {
            game.next_hand();
        } else {
            game.pass(1_000);
        }
    }
    assert!(!game.runs());
    let told = game.page(1).last().terms.clone();
    assert_eq!(told.blinds, Blinds { small: 20, big: 40 });
    let growth = told.growth.expect("they grow");
    assert_eq!(growth.to.big, 60);
    assert_eq!(growth.time.end_ms, began + 20 * MINUTE_MS);
    game.next_hand();
    assert_eq!(game.page(1).last().terms.blinds.big, 40);
    assert_eq!(game.state().hand.expect("a hand").seen.table.big_blind, 40);
    assert_eq!(moment(&game), began + 20 * MINUTE_MS);
}

/// An alarm comes a little later than it was asked for. That is no reason for
/// other blinds than those the pages were told.
#[test]
fn a_hand_that_is_dealt_late_has_the_blinds_that_were_told() {
    let now = 1_790_000_000_000;
    let mut session = Session::new(now);
    for member in [1, 2] {
        let mut person = Person::new(member);
        person.buy_in(2_000);
        person.place = Some(Place::new(seat(member as u8)));
        session.people.push(person);
    }
    // A tenth of a second more is missing when the hand should start.
    session.level_ms = 10 * MINUTE_MS - PAUSE_MS - 100;
    let settings = Settings {
        growth_ms: Some(10 * MINUTE_MS),
        ..Settings::default()
    };
    let mut table = Table::new(session, settings, now);
    for member in [1, 2] {
        table.opened(member, member, now);
    }
    let told = table.telling().to(1).terms;
    assert_eq!(told.blinds.big, 20);
    let deck = || Ok(Deck::in_order(Random(1).cards()).expect("every card once"));
    table.wake(now + PAUSE_MS + 700, deck).expect("a hand");
    let dealt = table.telling().to(1);
    assert!(dealt.hand.is_some());
    assert_eq!(dealt.terms, told);
}

/// Somebody changes another setting while a long hand has used up the time.
#[test]
fn another_setting_does_not_move_the_moment() {
    let long = [("blinds-grow", choice("10")), ("time-to-act", number(120))];
    let mut game = Game::dealt(9, &long);
    while game.now() < 1_790_000_000_000 + 12 * MINUTE_MS {
        game.pass(110_000);
        game.call();
    }
    assert!(game.runs());
    let before = moment(&game);
    assert!(before < game.now());
    game.set(&[("stack", number(3_000))]);
    assert_eq!(moment(&game), before);
}
