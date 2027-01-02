//! What becomes of a press: until when it waits, what the page says meanwhile,
//! and when it does not count. What each button plays is for [`turn`](super::turn).

use std::collections::BTreeSet;

use parties_plugin::client::Any;
use parties_plugin::client::build::{Color, rgb};
use parties_plugin::testing::TestPage;
use poker_rules::Action;

use super::room::{Around, SIZES, SMALL, UPRIGHT, WIDE, sized};
use crate::page::Page;
use crate::talk::{Act, State};
use crate::tests::support::{deck, number};

/// The colour of whoever is next.
const TURN: fn() -> Color = || rgb(0xFF, 0xC5, 0x34);

fn hands() -> [poker_rules::Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As")
}

/// The page of the seat 0 of two, who is next and has 10 to call.
fn turn() -> (TestPage<Page>, State) {
    let around = Around::dealt(2, hands(), &[]);
    let state = around.told(1);
    let mut page = TestPage::new(1);
    page.hear(&state);
    page.pass(1_000);
    (page, state)
}

fn has(page: &TestPage<Page>, key: &str) -> bool {
    page.nodes().iter().any(|node| node.key == key)
}

/// What went to the server part, without what else a press says.
fn acts(page: &mut TestPage<Page>) -> Vec<Act> {
    page.said().into_iter().map(|press| press.act).collect()
}

/// The same turn with something else that happened at the table.
fn meanwhile(state: &State) -> State {
    let mut state = state.clone();
    state.watchers.count += 1;
    if let Some(hand) = &mut state.hand {
        hand.seen.events.clear();
    }
    state
}

/// Somebody comes to watch, and the answer is still on its way: it waits on.
#[test]
fn what_else_happens_is_no_answer() {
    for key in ["call", "fold", "raise"] {
        let (mut page, state) = turn();
        page.press(key);
        assert_eq!(acts(&mut page).len(), 1);
        for _ in 0..3 {
            page.hear(&meanwhile(&state));
            page.pass(300);
            assert!(!has(&page, key), "{key} was pressed");
        }
        assert_eq!(acts(&mut page), []);
        // With another turn it is answered.
        let mut next = meanwhile(&state);
        next.turn.number += 2;
        page.hear(&next);
        assert!(has(&page, key));
    }
}

/// The finger was on its way to the amounts when the next turn began.
#[test]
fn an_amount_of_a_turn_before_is_none_of_this_one() {
    let (mut page, state) = turn();
    let mut next = meanwhile(&state);
    next.turn.number += 2;
    page.hear(&next);
    page.press_at_once("amount all");
    page.pass(1_000);
    page.press("raise");
    assert_eq!(acts(&mut page), [Act::Play(Action::RaiseTo(40))]);
}

/// The client gives a press the meaning its button had a moment ago. A wrong bet
/// is worse than one press more.
#[test]
fn a_raise_that_is_another_one_by_now_is_not_sent() {
    for size in SIZES {
        let (mut page, _) = turn();
        page.change(|context| sized(context, size));
        if !has(&page, "raise") {
            page.press("open raise");
            page.pass(300);
        }
        page.slide("slider", 500.0);
        page.press_at_once("raise");
        assert_eq!(acts(&mut page), [], "it was 40 then");
        assert!(has(&page, "raise"), "and can be pressed");
        page.pass(300);
        page.press_at_once("raise");
        assert_eq!(acts(&mut page), [Act::Play(Action::RaiseTo(500))]);
    }
}

/// So it is with everything that is for a certain amount.
#[test]
fn what_costs_more_by_now_is_not_sent() {
    for key in ["sit down", "sit 3"] {
        let mut around = Around::of(2, &[]);
        around.open(3);
        let mut state = around.told(3);
        let mut page: TestPage<Page> = TestPage::new(3);
        page.change(|context| sized(context, WIDE));
        page.hear(&state);
        page.pass(1_000);
        state.terms.stack = 5_000;
        page.hear(&state);
        page.press_at_once(key);
        assert_eq!(acts(&mut page), [], "{key} was for 2,000");
        page.pass(300);
        page.press(key);
        assert_eq!(page.said().pop().map(|press| press.stack), Some(5_000));
    }
    let mut around = Around::dealt(2, hands(), &[("stack", number(200))]);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call")]);
    around.comes_to_rest(2);
    let mut state = around.told(2);
    let mut page: TestPage<Page> = TestPage::new(2);
    page.hear(&state);
    page.pass(10_000);
    state.terms.stack = 400;
    page.hear(&state);
    page.press_at_once("buy in");
    assert_eq!(acts(&mut page), []);
    page.pass(300);
    page.press("buy in");
    assert_eq!(acts(&mut page), [Act::BuyIn]);
}

/// Whether anything on the page says whose turn it is: a word, a ring, a time or
/// a line in that colour.
fn says_it_is_their_turn(page: &TestPage<Page>) -> bool {
    let read = super::english::read_out(page);
    let mut nodes = page.nodes().iter();
    read.iter()
        .any(|one| one.contains("our turn") || one.ends_with(", next"))
        || nodes.any(|node| {
            matches!(node.element, Any::Progress(_) | Any::Clock(_))
                || node.key == "own" && node.style.border == Some(TURN())
        })
}

/// From the press on, for it is done. With the own plate of each page.
#[test]
fn after_a_press_nothing_says_it_is_ones_turn() {
    for size in [WIDE, UPRIGHT, SMALL, (200.0, 150.0)] {
        let (mut page, _) = turn();
        page.change(|context| sized(context, size));
        assert!(says_it_is_their_turn(&page), "{size:?}");
        if has(&page, "own") {
            assert_eq!(page.node("own").style.border, Some(TURN()));
        }
        if has(&page, "call") {
            page.press("call");
        } else {
            page.change(|context| sized(context, WIDE));
            page.press("call");
            page.change(|context| sized(context, size));
        }
        assert!(!says_it_is_their_turn(&page), "{size:?}");
        page.pass(3_000);
        assert!(says_it_is_their_turn(&page), "it was not answered");
    }
}

/// Who leaves in their own turn is told that, and not that they are next.
#[test]
fn who_leaves_in_their_turn_is_not_next() {
    let mut around = Around::dealt(3, hands(), &[]);
    let mut page: TestPage<Page> = TestPage::new(1);
    page.hear(&around.told(1));
    page.pass(1_000);
    page.press("open session");
    page.pass(300);
    page.press("session leave");
    let read = super::english::read_out(&page);
    let says = "You are leaving the table.";
    assert!(read.iter().any(|one| one == says), "{read:?}");
    assert!(!read.iter().any(|one| one.contains(" is next")), "{read:?}");
    around.press(1, "open session");
    around.press(1, "session leave");
    assert_eq!(around.bar(1)[0], says);
}

/// Who plays says who is next while it is not answered.
#[test]
fn after_a_press_it_says_what_was_done() {
    let (mut page, _) = turn();
    page.press("call");
    let read = super::english::read_out(&page);
    assert!(read.iter().any(|one| one == "You call 10."), "{read:?}");
}

/// What is read out by itself, each with its key: it is read again when either is
/// another one.
fn heard(around: &Around, member: u64) -> BTreeSet<(String, String)> {
    let nodes = around.page(member).nodes().iter();
    let said = nodes.filter_map(|node| match &node.element {
        Any::Text(label) if label.said => {
            Some((node.key.clone(), super::english::say(&label.text)))
        }
        _ => None,
    });
    said.filter(|(_, words)| !words.is_empty()).collect()
}

/// Of two the one with the big blind checks, and is first on the flop: two turns
/// one after the other, in the same words.
#[test]
fn a_turn_right_after_the_last_is_read_out_too() {
    let mut around = Around::dealt(2, hands(), &[]);
    around.press(1, "call");
    let before = heard(&around, 2);
    let turn = |all: &BTreeSet<(String, String)>| {
        let all = all.iter().filter(|(_, words)| words.starts_with("It is"));
        all.cloned().collect::<Vec<_>>()
    };
    assert_eq!(turn(&before)[0].1, "It is your turn. You can check.");
    around.press(2, "check");
    let after = heard(&around, 2);
    assert_eq!(turn(&after)[0].1, "It is your turn. You can check.");
    assert_ne!(turn(&after), turn(&before), "it is heard as a new one");
    // And what changes in the same turn does not read it once more.
    around.open(5);
    assert_eq!(turn(&heard(&around, 2)), turn(&after));
}

/// What was pressed is no turn, until nothing came of it.
#[test]
fn a_turn_that_is_done_is_not_read_out() {
    let (mut page, _) = turn();
    let says = |page: &TestPage<Page>| {
        let nodes = page.nodes().iter();
        let mut said = nodes.filter_map(|node| match &node.element {
            Any::Text(label) if label.said => Some(super::english::say(&label.text)),
            _ => None,
        });
        said.any(|words| words.starts_with("It is your turn"))
    };
    assert!(says(&page));
    page.press("call");
    assert!(!says(&page));
}
