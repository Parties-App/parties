//! "This session": what everybody won and lost, and for how much one plays.

use parties_plugin::client::Any;
use parties_plugin::client::build::{Color, ThemeColor};
use parties_plugin::server::Value;

use super::room::{Around, BESIDE, SMALL, UPRIGHT, WIDE, below};
use crate::tests::support::{choice, deal_next, deck, number};

/// The seat 0 has queens and nines, the seat 1 a pair of fours.
fn cards() -> [poker_rules::Card; 52] {
    deck(&["Ah 4c", "Qh 9c"], "Qd 9s 4h 2c 3s")
}

/// What is read of everybody in the session, in the order in which they are.
fn people(around: &Around, member: u64) -> Vec<String> {
    let things = super::english::things(around.page(member)).into_iter();
    let people = things.filter(|thing| thing.key.starts_with("person "));
    people.filter_map(|thing| thing.read).collect()
}

/// The number behind somebody, and its colour and that of their name.
fn written(around: &Around, member: u64, who: u64) -> (String, [Option<Color>; 2]) {
    let page = around.page(member);
    let texts = below(page, &format!("person {who}"))
        .into_iter()
        .filter_map(|at| {
            let node = &page.nodes()[at];
            match &node.element {
                Any::Text(label) => Some((super::english::say(&label.text), node.style.ink)),
                _ => None,
            }
        });
    let texts: Vec<_> = texts.collect();
    let (chips, ink) = texts.last().expect("their number").clone();
    (chips, [ink, texts[0].1])
}

/// One loses all and buys in again, and another one leaves for good.
#[test]
fn what_is_won_and_lost_is_written_and_adds_up_to_nothing() {
    let settings = [
        ("stack", number(200)),
        ("buy-in-again", Value::Toggle(true)),
    ];
    let mut around = Around::of(3, &settings);
    around.size(1, BESIDE);
    deal_next([deck(&["Ah 4c", "Kh 8c", "Qh 9c"], "Qd 9s 4h 2c 3s")], 1);
    around.pass(5_000);
    assert_eq!(people(&around, 1), ["Ada, 0", "Ben, 0", "Cleo, 0"]);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call")]);
    around.press(3, "fold");
    assert!(around.reads(1, "The cards decide."));
    assert_eq!(
        people(&around, 1),
        ["Ada, 0", "Ben, 0", "Cleo, 0"],
        "told too early"
    );
    around.comes_to_rest(1);
    let after = ["Ada, +202", "Ben, \u{2212}200", "Cleo, \u{2212}2"];
    assert_eq!(people(&around, 1), after, "as they came");

    around.press(2, "buy in");
    around.press(3, "open session");
    around.press(3, "session leave");
    around.pass(1_000);
    let ben = "Ben, \u{2212}200, bought in twice";
    assert_eq!(people(&around, 1), ["Ada, +202", ben, "Cleo, \u{2212}2"]);
    assert!(around.reads(1, ben));
    let sum: i64 = around
        .told(1)
        .session
        .people
        .iter()
        .map(|one| one.chips)
        .sum();
    assert_eq!(sum, 0);
    // The sign says it, and the colour only again; who left is still there.
    let (won, lost) = (written(&around, 1, 1), written(&around, 1, 2));
    assert_eq!((won.0.as_str(), lost.0.as_str()), ("+202", "\u{2212}200"));
    assert_ne!(won.1[0], lost.1[0]);
    assert_eq!(won.1[1], lost.1[1]);
    let left = written(&around, 1, 3);
    assert_eq!(left.1[1], Some(ThemeColor::QuietInk.into()));
    assert_ne!(left.1[1], won.1[1]);
}

#[test]
fn it_says_for_how_much_one_plays() {
    let settings = [("blinds-grow", choice("10")), ("stack", number(5_000))];
    let mut around = Around::dealt(2, cards(), &settings);
    around.press(1, "open session");
    for words in [
        "This session",
        "Since 20:14, 0 hands",
        "Won and lost so far, without this hand. Whoever buys in next gets 5,000.",
        "Blinds 25 and 50",
        "Then 50 and 100",
    ] {
        assert!(around.reads(1, words), "{words}: {:?}", around.read(1));
    }
    let panel = |around: &Around| {
        let nodes = around.page(1).nodes();
        let clocks = below(around.page(1), "session").into_iter();
        clocks
            .filter(|at| matches!(nodes[*at].element, Any::Clock(_)))
            .count()
    };
    assert_eq!(panel(&around), 1, "until they grow");
    assert!(
        !around.read(1).iter().any(|one| one.contains("watch")),
        "nobody does"
    );

    around.open(3);
    around.open(4);
    around.pass(1_000);
    assert!(around.reads(1, "2 people watch"));
    around.close(4);
    around.pass(1_000);
    assert!(around.reads(1, "1 person watches"));

    // Nobody plays any more, and the blinds wait.
    around.press(1, "fold");
    around.comes_to_rest(1);
    around.press(2, "open session");
    around.press(2, "session leave");
    around.pass(15_000);
    let read = around.read(1);
    let waits = read
        .iter()
        .find(|one| one.starts_with("Then 50 and 100, after 9:"));
    assert!(
        waits.is_some_and(|one| one.ends_with(" more of play.")),
        "{read:?}"
    );
    assert_eq!(panel(&around), 0);
}

/// Six pictures beside each other: more do not fit in the width.
#[test]
fn watchers_are_in_rows() {
    let mut around = Around::of(1, &[]);
    around.press(1, "open session");
    for (count, rows) in [
        (1, vec![1]),
        (6, vec![6]),
        (7, vec![6, 1]),
        (13, vec![6, 6, 1]),
    ] {
        while around.views.len() <= count {
            around.open(20 + around.views.len() as u64);
        }
        around.pass(1_000);
        let page = around.page(1);
        let nodes = page.nodes();
        let pictures = |at: &usize| {
            let children = nodes[*at].children.iter().map(|at| &nodes[*at as usize]);
            let mut elements = children.clone().map(|node| &node.element);
            let has_others = elements.any(|element| !matches!(element, Any::Avatar(_)));
            (!has_others).then(|| children.count())
        };
        let all = below(page, "session").into_iter();
        let all =
            all.filter(|at| matches!(nodes[*at].element, Any::Row) && nodes[*at].name.is_none());
        let all: Vec<_> = all
            .filter_map(|at| pictures(&at))
            .filter(|many| *many > 0)
            .collect();
        assert_eq!(all, rows, "{count}");
    }
}

#[test]
fn without_growing_blinds_nothing_is_said_of_them() {
    let settings = [("blinds-grow", choice("off"))];
    let mut around = Around::dealt(2, cards(), &settings);
    around.press(1, "open session");
    assert!(around.reads(1, "Blinds 10 and 20"));
    assert!(!around.read(1).iter().any(|one| one.starts_with("Then ")));
}

/// The panel opens and closes, and what one does in a turn stays in reach.
#[test]
fn the_panel_leaves_the_bar_free() {
    for size in [WIDE, UPRIGHT, SMALL] {
        let mut around = Around::dealt(2, cards(), &[]);
        around.size(1, size);
        around.press(1, "open session");
        let page = around.page(1);
        let high = page.node("session").style.height;
        let bar = page.node("bar").style.height;
        let (Some(high), Some(bar)) = (pixels(high), pixels(bar)) else {
            panic!("{high:?}, {bar:?}")
        };
        assert!(
            high > 150.0 && high + bar + 3.0 * 12.0 <= size.1,
            "{high} at {size:?}"
        );
        around.press(1, "close session");
        assert!(around.words(1, "session all").is_none() && around.reads(1, "Session"));
        around.press(1, "open session");
        around.press(1, "fold");
        assert!(around.reads(1, "Ben wins 20."));
    }
}

fn pixels(length: parties_plugin::client::build::Length) -> Option<f32> {
    match length {
        parties_plugin::client::build::Length::Pixels(pixels) => Some(pixels),
        _ => None,
    }
}
