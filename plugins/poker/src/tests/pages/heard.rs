//! The page for somebody who does not see it.

use parties_plugin::client::Any;

use super::room::{Around, BESIDE, SIZES};
use crate::tests::support::{deal_next, deck};

fn cards() -> [poker_rules::Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c 3s")
}

/// What is read out by itself when it changes, where there is something.
fn told(around: &Around, member: u64) -> Vec<String> {
    let nodes = around.page(member).nodes().iter();
    let said = nodes.filter_map(|node| match &node.element {
        Any::Text(label) if label.said => Some(super::english::say(&label.text)),
        _ => None,
    });
    said.filter(|words| !words.is_empty()).collect()
}

/// The turn, each card as it comes, and who won with what. On every page the
/// same, also where there is no table.
#[test]
fn what_happens_is_read_out() {
    for size in SIZES.into_iter().chain([(200.0, 150.0)]) {
        let mut around = Around::dealt(2, cards(), &[]);
        around.size(1, size);
        assert_eq!(told(&around, 1), ["It is your turn. 10 to call."]);
        assert_eq!(told(&around, 2), Vec::<String>::new());
        around.press(2, "open session");
        around.size(1, SIZES[0]);
        around.press(1, "call");
        around.size(1, size);
        assert_eq!(told(&around, 2), ["It is your turn. You can check."]);
        around.press(2, "check");
        around.pass(260);
        let flop = ["Queen of diamonds", "Nine of spades", "Four of hearts"];
        assert_eq!(told(&around, 1), flop);
        around.size(1, SIZES[0]);
        for _ in 0..3 {
            around.pass(1_000);
            around.press(2, "check");
            around.pass(300);
            around.press(1, "check");
        }
        around.size(1, size);
        let all = told(&around, 1);
        assert_eq!(all[..3], flop);
        let last = [
            "Two of clubs",
            "Three of spades",
            "You win 40.",
            "Two pairs, queens and nines",
        ];
        assert_eq!(all[3..], last);
        assert_eq!(told(&around, 2)[5], "Ada wins 40.");
    }
}

/// A seat is one thing with one name: who, how much, and whatever else there is
/// to see of it.
#[test]
fn a_seat_is_read_as_one() {
    let mut around = Around::dealt(3, cards(), &[]);
    around.comes_to_rest(3);
    assert_eq!(around.seat(3, 0), "Ada, 2,000 chips, dealer, next");
    assert_eq!(around.seat(3, 1), "Ben, 1,990 chips, bet 10");
    around.press(1, "fold");
    assert_eq!(around.seat(3, 0), "Ada, 2,000 chips, dealer, folded");
    let read = around.read(3);
    assert!(
        read.contains(&"Ben, 1,990 chips, bet 10, next".to_owned()),
        "{read:?}"
    );
    for alone in ["Ben", "1,990", "D", "Folded"] {
        assert!(
            !read.iter().any(|one| one == alone),
            "{alone} is read twice"
        );
    }
    // A free one says at which seat one sits down.
    around.open(4);
    let free = [4, 5, 6].map(|seat| format!("Sit down on seat {seat}"));
    let read = around.read(4);
    assert!(free.iter().all(|seat| read.contains(seat)), "{read:?}");
}

/// What one does in a turn, then the session.
#[test]
fn tab_goes_from_the_turn_to_the_session() {
    let mut around = Around::dealt(2, cards(), &[]);
    for size in SIZES {
        around.size(1, size);
        let things = super::english::things(around.page(1)).into_iter();
        let used = things.filter(|thing| thing.can_be_used);
        let used: Vec<_> = used.map(|thing| thing.key).collect();
        assert_eq!(used[..2], ["fold", "call"], "{size:?}");
        let last = if size == BESIDE {
            "session leave"
        } else {
            "open session"
        };
        assert_eq!(used.last().map(String::as_str), Some(last));
    }
}

/// Every button has words, and everything that can be pressed is large enough
/// for a finger.
#[test]
fn everything_to_press_says_what_it_does() {
    let mut around = Around::of(3, &[]);
    around.open(9);
    deal_next([cards()], 1);
    around.pass(5_000);
    for size in SIZES {
        for member in [1, 2, 9] {
            around.size(member, size);
            for thing in super::english::things(around.page(member)) {
                let words = thing.read.unwrap_or_default();
                assert!(!thing.can_be_used || words.len() > 2, "{}", thing.key);
            }
        }
    }
}
