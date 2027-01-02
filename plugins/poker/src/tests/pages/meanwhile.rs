//! What one can press while the end of a hand is on its way, and while there is
//! no answer yet: nothing that is done already, and nothing that would say how
//! the hand ended.

use parties_plugin::testing::TestPage;
use parties_plugin::text::timed;
use poker_rules::Card;

use super::room::{Around, BESIDE, SIZES, SMALL, WIDE, name, sized};
use crate::page::Page;
use crate::talk::{Act, Away, State, You};
use crate::tests::support::{deal_next, deck, number, seat};

/// What the three things that are not for everybody are pressed with.
const ALL: [&str; 3] = ["sit down", "buy in", "play again"];

fn loses() -> [Card; 52] {
    deck(&["Qs Qc", "Qh 9c"], "Qd 9s 4h 2c 3s")
}

fn two() -> Around {
    Around::dealt(2, loses(), &[("stack", number(200))])
}

/// Both bet all they have before the first card is on the table.
fn all_in(around: &mut Around, [one, other]: [u64; 2]) {
    around.presses(&[(one, "amount all"), (one, "raise")]);
    around.press(other, "call");
}

fn is_on_its_way(page: &TestPage<Page>) -> bool {
    page.look(|page, client| page.busy_ms(client.now())) > 0
}

/// Everything on the page with which one sits down.
fn seats(page: &TestPage<Page>) -> usize {
    let nodes = page.nodes().iter();
    nodes.filter(|node| node.key.starts_with("sit ")).count()
}

fn has(page: &TestPage<Page>, key: &str) -> bool {
    page.nodes().iter().any(|node| node.key == key)
}

/// A seat that is taken is no more to be had for who took it, and still for the
/// others.
#[test]
fn who_sits_down_meanwhile_is_offered_no_other_seat() {
    for size in SIZES {
        let mut around = two();
        for member in [3, 4] {
            around.open(member);
            around.size(member, size);
        }
        all_in(&mut around, [1, 2]);
        around.pass(600);
        around.press(3, "sit down");
        assert!(!around.told(3).you.sit_down, "it is done");
        let mut looks = 0;
        while is_on_its_way(around.page(3)) {
            assert_eq!(seats(around.page(3)), 0, "{size:?}, {looks}");
            assert!(seats(around.page(4)) > 0);
            around.pass(200);
            looks += 1;
        }
        assert!(looks > 10, "{looks}");
        assert_eq!(seats(around.page(3)), 0);
    }
}

/// Somebody is out since the hand before, and buys in while the others are all
/// in. Their chips are no secret of this hand.
#[test]
fn who_buys_in_meanwhile_has_chips_and_is_offered_no_more() {
    let mut around = Around::dealt(
        3,
        deck(&["Ah 3c", "5c 6c", "Qh 9c"], "Qd 9s 4h 2c As"),
        &[("stack", number(200))],
    );
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call"), (3, "fold")]);
    deal_next([deck(&["Ks Kc", "Jh Tc"], "Kd 9s 4h 2c 3s")], 1);
    while around.told(2).hand.is_none_or(|hand| hand.next().is_none()) {
        around.pass(500);
    }
    let next = |around: &Around| around.told(2).hand.and_then(|hand| hand.next());
    let one = next(&around).expect("somebody is next");
    all_in(&mut around, [one, 4 - one]);
    around.pass(600);
    assert!(is_on_its_way(around.page(2)) && has(around.page(2), "buy in"));
    assert_eq!(name(around.page(2), "seat 1"), "Ben, 0 chips");
    around.press(2, "buy in");
    assert!(!around.told(2).you.buy_in, "it is done");
    let mut looks = 0;
    while is_on_its_way(around.page(2)) {
        // The others are told of it within a second.
        for member in [2, one].into_iter().take(1 + looks / 5) {
            assert_eq!(name(around.page(member), "seat 1"), "Ben, 200 chips");
            let read = around.read(member);
            assert!(!read.iter().any(|one| one == "Out"), "{read:?}");
        }
        assert!(!has(around.page(2), "buy in"), "{looks}");
        around.pass(200);
        looks += 1;
    }
    assert!(looks > 10, "{looks}");
}

/// Each of the three by itself: what was allowed before the end and is allowed
/// now. What is new would say how the hand ended, and what is gone is done.
#[test]
fn what_one_may_press_was_allowed_before_the_end_and_is_now() {
    let nothing = You {
        sit_down: false,
        buy_in: false,
        play_again: false,
    };
    let may = |nth: usize, is_allowed: bool| {
        let mut you = nothing;
        *[&mut you.sit_down, &mut you.buy_in, &mut you.play_again][nth] = is_allowed;
        you
    };
    let mut around = two();
    let before = around.told(1);
    all_in(&mut around, [1, 2]);
    let over = around.told(1);
    for (nth, key) in ALL.into_iter().enumerate() {
        // One who watches sits down, and one who sits does the rest.
        let me = if nth == 0 { 9 } else { 1 };
        for (was, is) in [(true, true), (true, false), (false, true), (false, false)] {
            let mut page: TestPage<Page> = TestPage::new(me);
            let told = |state: &State, is_allowed| State {
                you: may(nth, is_allowed),
                ..state.clone()
            };
            page.hear(&told(&before, was));
            page.pass(1_000);
            assert_eq!(has(&page, key), was && nth == 0, "in a hand of one's own");
            page.hear(&told(&over, is));
            let mut looks = 0;
            while is_on_its_way(&page) {
                assert_eq!(has(&page, key), was && is, "{key}: {was}, {is}");
                page.pass(200);
                looks += 1;
            }
            assert!(looks > 10);
            assert_eq!(has(&page, key), is, "{key} at rest");
        }
    }
}

/// A page on which this can be pressed, and what it was told.
fn offers(key: &str) -> (TestPage<Page>, State) {
    let me = if key == "sit down" { 9 } else { 1 };
    let mut state = two().told(1);
    state.hand = None;
    state.you = You {
        sit_down: key == "sit down",
        buy_in: key == "buy in",
        play_again: key == "play again",
    };
    if key == "buy in" || key == "leave" {
        state.seats[0].chips = 0;
        state.seats[0].out = Some(timed(0, u64::MAX));
    }
    if key == "back" {
        state.seats[0].away = Some(Away {
            kept: timed(0, u64::MAX),
            has_page: true,
        });
    }
    let mut page = TestPage::new(me);
    page.change(|context| sized(context, BESIDE));
    page.hear(&state);
    page.pass(1_000);
    (page, state)
}

/// Somebody else comes to watch, and everybody is told. That is no answer: what
/// was pressed is not offered again before there is one.
#[test]
fn what_else_happens_is_no_answer_to_any_press() {
    for key in ["sit down", "buy in", "play again", "leave", "back"] {
        let (mut page, mut state) = offers(key);
        page.press(key);
        assert_eq!(page.said().len(), 1, "{key}");
        for _ in 0..3 {
            state.watchers.count += 1;
            page.hear(&state);
            page.pass(300);
            assert!(!has(&page, key), "{key} was pressed");
        }
        // Without any it can be pressed again.
        page.pass(3_000);
        assert!(has(&page, key), "{key}");
        page.press(key);
        // And this is one: what it was for is another thing now.
        match key {
            "leave" => state.seats[0].leaves = true,
            "back" => state.seats[0].away = None,
            _ => state.terms.stack = 400,
        }
        page.hear(&state);
        let is_done = ["leave", "back"].contains(&key);
        assert_eq!(has(&page, key), !is_done, "{key}");
        // Who is back waits for nothing more.
        let may_leave = ["buy in", "play again", "back"].contains(&key);
        assert_eq!(has(&page, "session leave"), may_leave, "{key}");
    }
}

/// Somebody was faster: one has an answer at once, and can take another seat.
#[test]
fn a_seat_somebody_else_took_is_an_answer() {
    let (mut page, mut state) = offers("sit down");
    page.press("sit 4");
    assert_eq!(page.said()[0].act, Act::SitDown(seat(4)));
    assert_eq!(seats(&page), 0);
    let mut other = state.seats[0].clone();
    (other.seat, other.member) = (seat(4), 20);
    state.seats.push(other);
    page.hear(&state);
    assert!(seats(&page) > 0);
    page.press("sit 5");
    assert_eq!(page.said()[0].act, Act::SitDown(seat(5)));
}

/// One did it on another page of one's own, and the finger was on its way to the
/// button of this one: there is nothing more to have by it.
#[test]
fn what_is_done_already_is_not_sent() {
    for key in ["sit down", "buy in", "play again"] {
        let (mut page, mut state) = offers(key);
        state.you = You {
            sit_down: false,
            buy_in: false,
            play_again: false,
        };
        page.hear(&state);
        assert!(!has(&page, key));
        page.press_what_was_there(key);
        assert_eq!(page.said(), [], "{key}");
    }
}

/// One presses, and the end of the hand comes before the answer: with that the
/// button stays away, whatever it was before the end.
#[test]
fn a_press_right_before_the_end_is_not_offered_again() {
    for size in [WIDE, SMALL] {
        let mut around = two();
        around.open(3);
        around.size(3, size);
        around.pass(1_000);
        let before = around.told(3);
        all_in(&mut around, [1, 2]);
        let over = around.told(3);
        let mut page: TestPage<Page> = TestPage::new(3);
        page.change(|context| sized(context, size));
        page.hear(&before);
        page.pass(1_000);
        page.press("sit down");
        page.hear(&over);
        page.pass(100);
        assert_eq!(seats(&page), 0, "not answered yet");
        around.press(3, "sit down");
        page.hear(&around.told(3));
        let mut looks = 0;
        while is_on_its_way(&page) {
            assert_eq!(seats(&page), 0);
            page.pass(200);
            looks += 1;
        }
        assert!(looks > 10);
    }
}
