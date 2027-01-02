//! The bar of a turn: what it offers, and what goes to the server part.

use parties_plugin::client::Any;
use parties_plugin::client::build::{Length, Weight};
use parties_plugin::testing::TestPage;
use poker_rules::{Action, Raise, Stage};

use super::room::{Around, SIZES, SMALL, UPRIGHT, WIDE, name, sized};
use crate::page::Page;
use crate::talk::{Act, Press, State};
use crate::tests::support::{Random, deck, number};

fn hands() -> [poker_rules::Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As")
}

/// The page of the seat 0 of two, who is next and has 10 to call.
fn turn() -> (TestPage<Page>, State) {
    let around = Around::dealt(2, hands(), &[]);
    let state = around.told(1);
    let mut page = TestPage::new(1);
    page.hear(&state);
    (page, state)
}

fn plays(page: &mut TestPage<Page>, state: &State, action: Action) {
    let press = Press {
        seen: state.turn,
        stack: state.terms.stack,
        act: Act::Play(action),
    };
    assert_eq!(page.said(), [press]);
}

/// What is written on a button, in English.
fn label(page: &TestPage<Page>, key: &str) -> String {
    match &page.node(key).element {
        Any::Button(button) => super::english::say(&button.label),
        other => panic!("{other:?}"),
    }
}

fn has(page: &TestPage<Page>, key: &str) -> bool {
    page.nodes().iter().any(|node| node.key == key)
}

/// Where the slider stands, and its ends.
fn slider(page: &TestPage<Page>) -> (f32, f32, f32, f32) {
    match &page.node("slider").element {
        Any::Slider(slider) => (slider.value, slider.least, slider.most, slider.step),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_button_plays_what_it_says() {
    for (key, words, action) in [
        ("fold", "Fold", Action::Fold),
        ("call", "Call 10", Action::Call),
        ("raise", "Raise to 40", Action::RaiseTo(40)),
    ] {
        let (mut page, state) = turn();
        assert_eq!(label(&page, key), words);
        // The main button is the one that is right most often.
        let Any::Button(button) = &page.node(key).element else {
            panic!("a button")
        };
        let is_main = button.weight == Weight::Primary;
        assert_eq!(is_main, key == "call", "{key}");
        page.press(key);
        plays(&mut page, &state, action);
    }
}

#[test]
fn with_nothing_to_call_one_checks() {
    let mut around = Around::dealt(2, hands(), &[]);
    around.press(1, "call");
    assert!(around.words(2, "call").is_none());
    assert_eq!(around.words(2, "check").as_deref(), Some("Check"));
    around.press(2, "check");
    let after = around.told(2);
    assert_eq!(after.turn.number, 2);
}

#[test]
fn the_amounts_set_what_is_raised_to() {
    let (mut page, state) = turn();
    assert_eq!(slider(&page), (40.0, 40.0, 2_000.0, 10.0));
    for (key, to) in [
        ("amount all", 2_000),
        ("amount half", 40),
        ("amount least", 40),
    ] {
        page.press(key);
        assert_eq!(slider(&page).0, to as f32);
        let to = if to == 2_000 {
            "2,000".to_owned()
        } else {
            to.to_string()
        };
        assert_eq!(label(&page, "raise"), format!("Raise to {to}"));
    }
    assert_eq!(page.said(), [], "nothing is played by it");
    page.press("amount all");
    page.pass(300);
    page.press("raise");
    plays(&mut page, &state, Action::RaiseTo(2_000));
}

/// It goes in steps of the small blind from the least raise, wherever it is let
/// go, and both ends can be reached.
#[test]
fn the_slider_goes_by_the_small_blind() {
    let (mut page, state) = turn();
    for (at, to) in [
        (40.0, "40"),
        (44.0, "40"),
        (46.0, "50"),
        (963.0, "960"),
        (1_994.0, "1,990"),
        (1_996.0, "2,000"),
        (2_000.0, "2,000"),
        (0.0, "40"),
    ] {
        page.slide("slider", at);
        assert_eq!(label(&page, "raise"), format!("Raise to {to}"), "{at}");
    }
    page.slide("slider", 963.0);
    page.pass(300);
    page.press("raise");
    plays(&mut page, &state, Action::RaiseTo(960));
}

/// Whatever there is to raise: what stands on the button can be raised to, and
/// it is never less than the least nor more than all.
#[test]
fn every_raise_the_page_offers_is_one() {
    let (_, mut state) = turn();
    let mut random = Random(11);
    for _ in 0..80 {
        let all = 1_u64 << random.between(1, 53);
        let least = random.between(1, all - 1);
        let most = random.between(least + 1, all);
        let small = random.between(1, least);
        let half_pot = random.between(least, most);
        let table = &mut state.hand.as_mut().expect("a hand").seen.table;
        table.small_blind = small;
        table.big_blind = small * 2;
        let Stage::Next(choices) = &mut table.stage else {
            panic!("somebody is next")
        };
        choices.raise = Raise::Between {
            least,
            most,
            half_pot,
        };
        let mut page: TestPage<Page> = TestPage::new(1);
        page.hear(&state);
        let (at, first, last, _) = slider(&page);
        assert_eq!(at, first);
        let raises = |page: &mut TestPage<Page>, place: Option<f32>| -> u64 {
            if let Some(place) = place {
                page.slide("slider", place);
                page.pass(300);
            }
            page.press("raise");
            let said = page.said().pop().expect("a press");
            // The answer that it was not taken, for the next try.
            page.pass(3_000);
            match said.act {
                Act::Play(Action::RaiseTo(to)) => to,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(raises(&mut page, None), least);
        let middle = first + (last - first) * (random.between(0, 100) as f32 / 100.0);
        let to = raises(&mut page, Some(middle));
        assert!((least..=most).contains(&to), "{to} of {least} to {most}");
        let in_steps = (to - least).is_multiple_of(small);
        assert!(to == most || in_steps, "{to} from {least} by {small}");
        assert_eq!(raises(&mut page, Some(first)), least);
        assert_eq!(raises(&mut page, Some(last)), most);
    }
}

#[test]
fn with_too_few_chips_there_is_only_all_in() {
    let settings = [("stack", number(200))];
    let mut around = Around::dealt(3, hands(), &settings);
    // 150 of 200: the others cannot raise by as much again.
    around.at(1, |page| page.slide("slider", 150.0));
    around.presses(&[(1, "raise")]);
    for size in SIZES {
        around.size(2, size);
        let page = around.page(2);
        assert_eq!(label(page, "all in"), "All in");
        assert_eq!(name(page, "all in"), "All in with 200");
        for key in ["slider", "raise", "open raise", "amount all"] {
            assert!(!has(page, key), "{key} at {size:?}");
        }
    }
    around.press(2, "all in");
    let table = around.told(3).hand.expect("a hand").seen.table;
    assert_eq!((table.seats[1].bet, table.seats[1].all_in), (200, true));
    // And now there is no more to raise at all.
    assert!(around.words(3, "call").is_some());
    assert!(around.words(3, "all in").is_none() && around.words(3, "raise").is_none());
}

/// The bar says what one did before the server part has answered, and nothing
/// more can be pressed.
#[test]
fn a_press_counts_once_and_at_once() {
    for (key, says) in [
        ("fold", "You fold."),
        ("call", "You call 10."),
        ("raise", "You raise to 40."),
    ] {
        for size in [WIDE, UPRIGHT] {
            let (mut page, _) = turn();
            page.change(|context| sized(context, size));
            if size == UPRIGHT && key == "raise" {
                page.press("open raise");
                page.pass(300);
            }
            page.press(key);
            // A finger that comes down twice.
            page.pass(50);
            page.press_what_was_there(key);
            assert!(!has(&page, key));
            assert_eq!(page.said().len(), 1);
            let bar = super::english::read_out(&page);
            assert!(bar.iter().any(|one| one == says), "{bar:?}");
            // No answer came: one can try again.
            page.pass(3_000);
            assert!(
                has(
                    &page,
                    if size == UPRIGHT {
                        "open raise"
                    } else {
                        "raise"
                    }
                ) || has(&page, key)
            );
        }
    }
}

/// The server part is behind. What was pressed waits and goes once, for the turn
/// it was pressed in.
#[test]
fn what_cannot_go_yet_goes_later() {
    let (mut page, state) = turn();
    page.takes_nothing(true);
    page.press("call");
    assert!(!has(&page, "call"));
    page.pass(300);
    assert_eq!(page.said(), []);
    page.takes_nothing(false);
    plays(&mut page, &state, Action::Call);
}

#[test]
fn what_was_chosen_stays_for_the_turn_and_no_longer() {
    let (mut page, mut state) = turn();
    page.slide("slider", 500.0);
    // Somebody came to watch, or bought in.
    state.watchers.count += 1;
    if let Some(hand) = &mut state.hand {
        hand.seen.events.clear();
    }
    page.hear(&state);
    assert_eq!(slider(&page).0, 500.0);
    page.change(|context| sized(context, UPRIGHT));
    page.press("open raise");
    page.hear(&state);
    assert_eq!(slider(&page).0, 500.0, "and the bar stays open");
    state.turn.number += 2;
    page.hear(&state);
    assert!(
        !has(&page, "slider"),
        "another turn begins with the three buttons"
    );
    page.press("open raise");
    assert_eq!(slider(&page).0, 40.0);
}

/// A finger needs 44 for the amounts and as much for the slider below them. The
/// bar is as high when it says something too, or the table would jump.
#[test]
fn the_lying_bar_is_higher_under_a_finger_whatever_it_has() {
    let (mut page, state) = turn();
    let mut all_in = state.clone();
    let hand = all_in.hand.as_mut().expect("a hand");
    let Stage::Next(choices) = &mut hand.seen.table.stage else {
        panic!("a turn")
    };
    choices.raise = Raise::AllIn { to: 200 };
    all_in.turn.number += 2;
    let mut others = all_in.clone();
    others.hand = None;
    for (is_touch, high) in [(false, 96.0), (true, 112.0)] {
        for state in [&state, &all_in, &others] {
            page.hear(state);
            for size in [(640.0, 520.0), WIDE, super::room::BESIDE] {
                page.change(|context| {
                    sized(context, size);
                    context.touch = is_touch;
                });
                let bar = &page.node("bar").style;
                assert_eq!(bar.height, Length::Pixels(high), "{size:?}");
                if size.0 < 1_000.0 {
                    page.press("open session");
                    let panel = page.node("session").style.height;
                    let left = size.1 - high - 3.0 * 12.0;
                    assert_eq!(panel, Length::Pixels(left), "{size:?}");
                    page.press("close session");
                }
            }
        }
    }
    // Below each other each button has its own line already.
    page.hear(&state);
    for (size, high) in [(UPRIGHT, 148.0), (SMALL, 112.0)] {
        page.change(|context| sized(context, size));
        assert_eq!(page.node("bar").style.height, Length::Pixels(high));
    }
}

/// What a page that is behind sends is for the turn it showed.
#[test]
fn a_press_is_for_the_turn_it_was_made_in() {
    let (mut page, state) = turn();
    page.pass(1_000);
    let mut later = state.clone();
    later.turn.number += 2;
    page.hear(&later);
    // The finger was on its way when the page changed.
    page.press_at_once("call");
    let seen = page.said().pop().map(|press| press.seen);
    assert_eq!(seen, Some(state.turn));
}

#[test]
fn the_upright_bar_opens_for_the_amount() {
    let (mut page, state) = turn();
    for size in [UPRIGHT, SMALL] {
        page.change(|context| sized(context, size));
        let keys = ["fold", "call", "open raise"];
        assert!(keys.iter().all(|key| has(&page, key)));
        assert!(!has(&page, "slider"));
        page.press("open raise");
        assert!(keys.iter().all(|key| !has(&page, key)));
        assert_eq!(has(&page, "amount all"), size == UPRIGHT);
        // The table gets the room of the head.
        assert!(!has(&page, "head") && !has(&page, "open session"));
        page.press("close raise");
        assert!(keys.iter().all(|key| has(&page, key)));
        assert!(has(&page, "head") && has(&page, "open session"));
    }
    page.press("open raise");
    page.slide("slider", 120.0);
    page.pass(300);
    page.press("raise");
    plays(&mut page, &state, Action::RaiseTo(120));
}

/// Tab goes by the order of the page.
#[test]
fn what_one_does_in_a_turn_comes_first() {
    let (page, _) = turn();
    let things = super::english::things(&page).into_iter();
    let keys = things
        .filter(|thing| thing.can_be_used)
        .map(|thing| thing.key);
    let keys: Vec<_> = keys.collect();
    let turn = [
        "fold",
        "call",
        "amount least",
        "amount half",
        "amount all",
        "slider",
        "raise",
    ];
    assert_eq!(keys[..7], turn);
    assert_eq!(keys[7..], ["open session"]);
}
