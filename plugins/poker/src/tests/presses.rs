//! What a page sends, also one that is not ours.

use parties_plugin::server::Value;
use poker_rules::Action;

use super::support::{Game, number, seat};
use crate::server::{MAX_PRESSES, PRESSES_MS};
use crate::talk::{Act, Press, State, Turn};

/// The state without what is told to one page alone.
fn of_the_table(game: &Game) -> State {
    game.state()
}

/// Presses it, and sees that nothing came of it but an answer.
fn is_ignored(game: &mut Game, member: u64, seen: Turn, act: Act) {
    let page = game.pages_of(member)[0];
    let (before, told) = (of_the_table(game), game.pages[&page].told.len());
    let file = std::fs::read(game.kept()).ok();
    game.press_at(page, seen, act);
    assert_eq!(of_the_table(game), before, "{act:?}");
    assert_eq!(std::fs::read(game.kept()).ok(), file);
    let page = &game.pages[&page].told;
    assert_eq!(page.len(), told + 1, "{act:?} is answered");
    assert_eq!(page[told].turn, before.turn);
    assert!(
        page[told]
            .hand
            .iter()
            .all(|hand| hand.seen.events.is_empty())
    );
}

#[test]
fn only_who_is_next_acts_and_only_as_the_rules_let_them() {
    let mut game = Game::dealt(3, &[]);
    game.open(4);
    let seen = game.state().turn;
    for act in [Action::Fold, Action::Call, Action::RaiseTo(200)] {
        for member in [2, 3, 4] {
            is_ignored(&mut game, member, seen, Act::Play(act));
        }
    }
    for act in [
        Action::Check,
        Action::RaiseTo(0),
        Action::RaiseTo(39),
        Action::RaiseTo(2_001),
        Action::RaiseTo(u64::MAX),
    ] {
        is_ignored(&mut game, 1, seen, Act::Play(act));
    }
    game.raise(40);
    assert_eq!(game.next(), Some(2));
}

#[test]
fn of_two_pages_the_first_press_counts() {
    let mut game = Game::dealt(2, &[]);
    let (first, second) = (game.pages_of(1)[0], game.open(1));
    let seen = game.pages[&second].last().turn;
    assert_eq!(seen, game.pages[&first].last().turn);
    game.press_at(second, seen, Act::Play(Action::RaiseTo(100)));
    game.press(2, Act::Play(Action::RaiseTo(300)));
    // Their turn again, and this is for the one before.
    assert_eq!(game.next(), Some(1));
    is_ignored(&mut game, 1, seen, Act::Play(Action::Fold));
    let states = [first, second].map(|page| game.pages[&page].last().clone());
    assert_eq!(states[0].seats, states[1].seats);
    assert_eq!(
        states[0].hand.as_ref().map(|hand| &hand.seen.table),
        states[1].hand.as_ref().map(|hand| &hand.seen.table)
    );
}

#[test]
fn what_was_pressed_for_another_turn_or_hand_is_too_late() {
    let mut game = Game::dealt(2, &[]);
    let seen = game.state().turn;
    game.call();
    game.check();
    // The seat 1 is the first after the flop, and their turn is another one.
    for other in [
        seen,
        Turn {
            number: 99,
            ..game.state().turn
        },
        Turn {
            hand: seen.hand - 1,
            ..game.state().turn
        },
    ] {
        is_ignored(&mut game, 2, other, Act::Play(Action::Check));
    }
    game.fold();
    let old = game.state().turn;
    game.next_hand();
    assert_ne!(game.state().turn.hand, old.hand);
    game.open(3);
    is_ignored(&mut game, 3, old, Act::SitDown(seat(5)));
}

/// Pressed twice, with a hand between that took all of it.
#[test]
fn a_buy_in_counts_only_for_the_hand_it_was_pressed_in() {
    let mut game = Game::of(2, &[]);
    for _ in 0..40 {
        game.rest();
        while !game.runs() {
            game.next_hand();
        }
        game.raise(2_000);
        if game.runs() {
            game.call();
        }
        let out = [1, 2].into_iter().find(|member| game.chips(*member) == 0);
        let Some(out) = out else { continue };
        let first = game.state().turn;
        game.press(out, Act::BuyIn);
        game.next_hand();
        game.raise(2_000);
        game.call();
        if game.chips(out) == 0 {
            is_ignored(&mut game, out, first, Act::BuyIn);
            return;
        }
        game.press(3 - out, Act::BuyIn);
    }
    panic!("nobody lost twice");
}

/// The setting changed between what the page showed and the press on it.
#[test]
fn chips_are_taken_only_for_as_many_as_the_page_showed() {
    let mut game = Game::dealt(2, &[("buy-in-again", Value::Toggle(true))]);
    game.raise(2_000);
    game.call();
    let out = [1, 2].into_iter().find(|member| game.chips(*member) == 0);
    let out = out.expect("one lost everything");
    game.open(3);
    game.set(&[("stack", number(50_000))]);
    for (member, act) in [(out, Act::BuyIn), (3, Act::SitDown(seat(5)))] {
        let page = game.pages_of(member)[0];
        let seen = game.state().turn;
        let press = |stack| Press { seen, stack, act };
        let before = game.state();
        game.press_for(page, press(2_000));
        assert_eq!(game.state(), before);
        game.press_for(page, press(50_000));
        assert_eq!(game.chips(member), 50_000);
    }
}

#[test]
fn who_leaves_has_left_whatever_the_page_showed() {
    let mut game = Game::dealt(2, &[]);
    let old = game.state().turn;
    game.fold();
    game.next_hand();
    let page = game.pages_of(1)[0];
    game.press_at(page, old, Act::Leave);
    assert!(game.sitting(1).is_none_or(|sitting| sitting.leaves));
}

#[test]
fn what_is_no_message_is_answered_and_does_nothing() {
    let mut game = Game::dealt(2, &[]);
    let before = game.state();
    let page = game.pages_of(1)[0];
    // A seat the table does not have, a longer one, and nothing.
    for bytes in [&[1, 1, 0, 9][..], &[0; 400], &[]] {
        game.server.say_bytes(page, bytes);
        assert_eq!(game.server.told(page).len(), 1, "{bytes:?}");
    }
    assert_eq!(game.state(), before);
    assert!(game.server.party().log().is_empty());
}

/// Somebody with a client of their own says everything all the time. The others
/// are told no more often for it, and play.
#[test]
fn who_presses_all_the_time_is_not_listened_to() {
    let mut game = Game::dealt(3, &[]);
    let page = game.open(4);
    let told = |game: &Game, member| game.page(member).told.len();
    let (mine, others) = (told(&game, 4), told(&game, 1));
    let start = game.now();
    for round in 0..3_000 {
        let act = match round % 3 {
            0 => Act::SitDown(seat(8)),
            1 => Act::Leave,
            _ => Act::Play(Action::Fold),
        };
        let seen = game.state().turn;
        game.press_at(page, seen, act);
        game.pass(2);
    }
    let windows = (game.now() - start) / PRESSES_MS + 1;
    // An answer to each that was heard, and one each second with the others.
    let most = windows * u64::from(MAX_PRESSES) + 6 + 1;
    assert!((told(&game, 4) - mine) as u64 <= most);
    assert!(told(&game, 1) - others <= 7, "{}", told(&game, 1) - others);
    assert_eq!(game.next(), Some(1));
    game.fold();
    assert_eq!(game.next(), Some(2));
    // Too much at one table is too much at every one, and later it is over.
    game.rest();
    game.press(4, Act::SitDown(seat(7)));
    assert!(game.sitting(4).is_some());
}

/// Ten pages are one person, and so are two tables.
#[test]
fn who_presses_on_many_pages_is_heard_as_often_as_on_one() {
    let mut game = Game::of(2, &[]);
    let _ = game.server.party().clone().channel(2, "Kitchen", true);
    let second = game.server.start_activity(2, 1).expect("another channel");
    let tables = [game.activity, second];
    let pages: Vec<_> = (0..10)
        .map(|page| game.server.open(tables[page % 2], 7))
        .collect();
    let answers = |game: &mut Game| -> usize {
        let told = pages.iter().map(|page| game.server.told(*page).len());
        told.sum()
    };
    answers(&mut game);
    for round in 0..5 {
        for page in &pages {
            let seen = Turn {
                hand: round,
                number: 0,
            };
            let press = Press {
                seen,
                stack: 0,
                act: Act::Back,
            };
            game.server.say(*page, &press);
        }
    }
    assert_eq!(answers(&mut game), MAX_PRESSES as usize);
    // The others are heard all the while.
    let page = game.open(8);
    let before = game.pages[&page].told.len();
    game.press(8, Act::Back);
    assert_eq!(game.pages[&page].told.len(), before + 1);
}

#[test]
fn what_is_no_message_counts_as_a_press() {
    let mut game = Game::dealt(2, &[]);
    // They sat down with one.
    game.pass(PRESSES_MS);
    let page = game.pages_of(1)[0];
    for _ in 0..3 * MAX_PRESSES {
        game.server.say_bytes(page, &[0xFF; 9]);
    }
    assert_eq!(game.server.told(page).len(), MAX_PRESSES as usize);
    // They used up all they have, and not even this is heard.
    game.press(1, Act::Play(Action::Fold));
    assert!(game.runs());
    game.pass(PRESSES_MS);
    game.press(1, Act::Play(Action::Fold));
    assert!(!game.runs());
}

/// What the page showed was a game that is over, and this is the same one.
#[test]
fn play_again_counts_only_for_the_game_the_page_showed() {
    let mut game = Game::dealt(2, &[("buy-in-again", Value::Toggle(false))]);
    let out = loop {
        game.rest();
        let old = game.state().turn;
        game.raise(2_000);
        game.call();
        if let Some(out) = [1, 2].into_iter().find(|member| game.chips(*member) == 0) {
            let earlier = Turn {
                hand: old.hand - 1,
                ..old
            };
            is_ignored(&mut game, out, earlier, Act::PlayAgain);
            break out;
        }
        game.next_hand();
    };
    let (page, seen) = (game.pages_of(out)[0], game.state().turn);
    let before = game.state();
    let act = Act::PlayAgain;
    game.press_for(
        page,
        Press {
            seen,
            stack: 500,
            act,
        },
    );
    assert_eq!(game.state(), before);

    // Nobody begins a game alone.
    game.press(3 - out, Act::Leave);
    assert!(!game.state_of(out).you.play_again);
    is_ignored(&mut game, out, seen, act);
    game.sit(3 - out, 5);
    game.press_for(
        page,
        Press {
            seen,
            stack: 2_000,
            act,
        },
    );
    assert_eq!(game.chips(out), 2_000);
}
