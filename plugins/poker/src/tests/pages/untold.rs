//! Until the cards and the chips have come, a page says nothing of how the hand
//! ended, whatever else happens at the table meanwhile. That nothing at all tells
//! it is for the walk in [`exchange`](super::exchange); here each thing the end
//! changes is looked at by its name.

use parties_plugin::client::Any;
use parties_plugin::server::Value;
use parties_plugin::testing::TestPage;
use poker_rules::Card;

use super::belongs::holds;
use super::cards::keys;
use super::room::{Around, BESIDE, SIZES, SMALL, below, sized};
use crate::page::Page;
use crate::tests::support::{choice, deck, number};

/// The second seat has queens, the first wins with a full house or loses with
/// two pairs.
const BOARD: &str = "Qd 9s 4h 2c";

fn cards(wins: bool) -> [Card; 52] {
    let last = if wins { "9h" } else { "3s" };
    deck(&["Kh Kc", "Qh 9c"], &format!("{BOARD} {last}"))
}

fn loses() -> [Card; 52] {
    deck(&["Qs Qc", "Qh 9c"], &format!("{BOARD} 3s"))
}

/// Both bet all they have before the first card is on the table.
fn all_in(around: &mut Around) {
    around.presses(&[(1, "amount all"), (1, "raise")]);
    around.press(2, "call");
}

fn two(cards: [Card; 52]) -> Around {
    let mut around = Around::dealt(2, cards, &[("stack", number(200))]);
    around.size(1, BESIDE);
    all_in(&mut around);
    around
}

/// Whether the page still has something to show of the hand.
fn is_on_its_way(around: &Around, member: u64) -> bool {
    let busy = |page: &crate::page::Page, now| page.busy_ms(now) > 0;
    around
        .page(member)
        .look(|page, client| busy(page, client.now()))
}

/// Somebody opens a page, sits down, leaves, or buys in again: with each of it
/// everybody is told a state that has the end and nothing of how it came.
#[test]
fn what_happens_meanwhile_tells_no_result() {
    let mut around = Around::dealt(2, loses(), &[("stack", number(200))]);
    around.open(3);
    all_in(&mut around);
    // Who wants nothing to move has the result at once, and may act on it.
    around.at(1, |page| page.change(|one| one.still = true));
    let mut seen = 0;
    while is_on_its_way(&around, 2) {
        seen += 1;
        match seen {
            2 => around.open(4),
            6 => around.press(1, "buy in"),
            8 => around.close(4),
            _ => {}
        }
        for member in [2, 3] {
            around.size(member, BESIDE);
            if !is_on_its_way(&around, member) {
                continue;
            }
            let read = around.read(member);
            for before in ["Ada, 0", "Ben, 0", "Since 20:14, 0 hands"] {
                let has = read.iter().any(|one| one == before);
                assert!(has, "{seen}: {before} of {read:?}");
            }
            if around.bar(member)[0] == "The cards decide." {
                assert_eq!(around.seat(member, 0), "Ada, 0 chips, dealer, all in");
                assert_eq!(around.seat(member, 1), "Ben, 0 chips, all in");
            }
        }
        around.pass(250);
    }
    assert!(seen > 12, "{seen}");
    around.pass(1_000);
    for after in [
        "Ada, \u{2212}200, bought in twice",
        "Ben, +200",
        "Since 20:14, 1 hand",
    ] {
        assert!(around.reads(2, after), "{after}: {:?}", around.read(2));
    }
}

/// Whoever has more goes on if they win, and nobody if they lose: only with the
/// one the time until the blinds grow stands still.
#[test]
fn the_blinds_say_nothing_of_who_won() {
    let growth = |wins| {
        let settings = [("stack", number(200)), ("blinds-grow", choice("10"))];
        let deck = |wins| if wins { cards(true) } else { loses() };
        let mut around = Around::dealt(2, deck(false), &settings);
        // One blind goes to the second, and then the second deals.
        around.press(1, "fold");
        crate::tests::support::deal_next([deck(wins)], 1);
        around.pass(7_000);
        around.size(1, BESIDE);
        around.presses(&[(2, "amount all"), (2, "raise")]);
        around.press(1, "call");
        let words = |around: &Around| {
            let read = around.read(1).into_iter();
            read.filter(|one| one.starts_with("Then ") || one.starts_with("Blinds "))
                .collect::<Vec<_>>()
        };
        let mut all = Vec::new();
        while is_on_its_way(&around, 1) {
            all.push(words(&around));
            around.pass(200);
        }
        (all, words(&around))
    };
    let ((one, one_ends), (other, its_ends)) = (growth(true), growth(false));
    assert_eq!(one, other);
    assert!(
        one.len() > 15
            && one
                .iter()
                .all(|words| *words == ["Blinds 1 and 2", "Then 2 and 4"])
    );
    let stands = |words: &[String]| words[1].ends_with(" more of play.");
    assert_ne!(
        stands(&one_ends),
        stands(&its_ends),
        "{one_ends:?} {its_ends:?}"
    );
}

/// When the time for it is over the next hand has larger blinds, and the state
/// has them with the end of this one.
#[test]
fn the_blinds_of_the_hand_stay_until_its_end_is_shown() {
    let mut around = Around::dealt(2, loses(), &[("stack", number(200))]);
    let mut page: TestPage<Page> = TestPage::new(1);
    page.hear(&around.told(1));
    page.pass(1_000);
    all_in(&mut around);
    let mut state = around.told(1);
    (state.terms.blinds.small, state.terms.blinds.big) = (2, 4);
    page.change(|context| sized(context, BESIDE));
    page.hear(&state);
    let reads = |page: &TestPage<Page>, words: &str| {
        let read = super::english::read_out(page);
        read.iter().any(|one| one == words)
    };
    let mut seen = 0;
    while page.look(|page, client| page.busy_ms(client.now())) > 0 {
        assert!(reads(&page, "Blinds 1 and 2"));
        page.pass(200);
        seen += 1;
    }
    assert!(seen > 15 && reads(&page, "Blinds 2 and 4"));
}

/// Without a second buy-in who has nothing watches, and may sit down again when
/// the game is over: whether it will be is not told by that button.
#[test]
fn whether_one_may_sit_down_says_nothing_of_who_won() {
    let split = || deck(&["2c 3c", "2d 3d"], "Ah Kh Qh Jh Th");
    for (cards, is_over) in [(cards(true), true), (split(), false)] {
        let settings = [
            ("stack", number(200)),
            ("buy-in-again", Value::Toggle(false)),
        ];
        let lost = deck(&["5c 6d", "Ah Ac", "Qh 9c"], "Qd 9s 4h 2c As");
        let mut around = Around::dealt(3, lost, &settings);
        // The third is in for all they have, and is out.
        around.press(1, "fold");
        around.press(2, "call");
        around.presses(&[(3, "amount all"), (3, "raise"), (2, "call")]);
        crate::tests::support::deal_next([cards], 1);
        around.comes_to_rest(1);
        let out = around
            .told(1)
            .seats
            .iter()
            .find(|one| one.chips == 0)
            .cloned();
        let out = out.expect("somebody lost all").member;
        around.press(out, "leave");
        around.pass(8_000);
        let may = |around: &Around| {
            let nodes = around.page(out).nodes().iter();
            nodes.filter(|node| node.key.starts_with("sit ")).count()
        };
        assert_eq!(may(&around), 0);
        for _ in 0..2 {
            let next = around.told(1).hand.and_then(|hand| hand.next());
            let next = next.expect("somebody is next");
            for key in ["amount all", "raise", "all in", "call"] {
                let page = around.page(next);
                if page.nodes().iter().any(|node| node.key == key) {
                    around.presses(&[(next, key)]);
                }
            }
        }
        assert_eq!(around.bar(out), ["The cards decide."]);
        while is_on_its_way(&around, out) {
            assert_eq!(may(&around), 0, "{:?}", around.bar(out));
            around.pass(100);
        }
        assert_eq!(may(&around) > 0, is_over);
    }
}

/// It was not there when the hand ended, and is not told more than the others:
/// the cards come as on their pages, the result not before it is on those, and
/// the balances in place of which there is a word.
#[test]
fn a_page_that_is_opened_in_the_middle_waits_with_the_others() {
    let boards = |around: &Around, member| keys(around.page(member), "board ").len();
    for size in SIZES {
        for after in [0, 300, 1_000, 1_900, 2_600, 3_400] {
            let mut around = two(loses());
            around.pass(after);
            around.open(6);
            around.size(6, size);
            if size != BESIDE {
                around.press(6, "open session");
            }
            let mut waited = false;
            while is_on_its_way(&around, 6) {
                let is_told = around.bar(6)[0] != "The cards decide.";
                assert!(!is_told || around.bar(1)[0] == "Ben wins 400.", "{after}");
                assert!(boards(&around, 6) <= boards(&around, 1), "{after}");
                let read = around.read(6);
                assert!(read.contains(&"Since 20:14, 0 hands".to_owned()));
                let waits = "Who won and lost what is told when this hand is over.";
                assert!(read.contains(&waits.to_owned()), "{read:?}");
                assert!(
                    !read
                        .iter()
                        .any(|one| one.contains("200,") || one == "Ada, 0")
                );
                waited = true;
                around.pass(100);
            }
            assert!(waited, "{after}");
            assert!(holds(around.page(6), size));
            assert_eq!(around.bar(6)[0], "Ben wins 400.");
            assert!(around.reads(6, "Ben, +200") && around.reads(6, "Ada, \u{2212}200"));
        }
    }
    // When it is told everywhere it is there at once.
    let mut around = two(loses());
    around.pass(5_000);
    around.open(6);
    assert!(holds(around.page(6), super::room::WIDE));
    assert_eq!(around.bar(6)[0], "Ben wins 400.");
}

/// The cards are all there, and the last chips still go into the pot.
#[test]
fn a_page_that_is_opened_at_a_showdown_waits_too() {
    let mut around = Around::dealt(2, cards(true), &[]);
    around.press(1, "call");
    around.press(2, "check");
    for street in 0..3 {
        around.comes_to_rest(1);
        around.press(2, "check");
        around.comes_to_rest(1);
        if street == 2 {
            around.press(1, "raise");
            around.press(2, "call");
        } else {
            around.press(1, "check");
        }
    }
    around.pass(50);
    around.open(6);
    let mut waited = false;
    while is_on_its_way(&around, 6) {
        let is_told = |member| around.bar(member)[0] == "Ada wins 80.";
        let others_are_told = around.bar(1)[0] == "You win 80.";
        assert!(!is_told(6) || others_are_told);
        waited |= !is_told(6);
        around.pass(50);
    }
    assert!(waited);
    assert_eq!(around.bar(6)[0], "Ada wins 80.");
}

/// The name of one's own hand would say what is still to come. With one last card
/// it is a full house, and with the other one not.
#[test]
fn the_own_hand_has_its_name_when_all_its_cards_are_there() {
    for (wins, called) in [
        (true, "Full house, nines and queens"),
        (false, "Two pairs, queens and nines"),
    ] {
        let mut around = two(cards(wins));
        while is_on_its_way(&around, 1) {
            let name = around.words(1, "own hand");
            if keys(around.page(1), "board ").len() < 5 || name.is_some() {
                let is_there = around.bar(1)[0] != "The cards decide.";
                assert_eq!(name, is_there.then(|| called.to_owned()));
            }
            around.pass(50);
        }
        assert_eq!(around.words(1, "own hand").as_deref(), Some(called));
    }
}

/// The seats that are free are drawn at a large table for who may take one: that
/// too is as it was before.
#[test]
fn a_large_table_shows_no_free_seat_before_the_result() {
    let settings = [
        ("stack", number(200)),
        ("buy-in-again", Value::Toggle(false)),
    ];
    let cards = deck(&["Qs Qc", "5c 6d"], &format!("{BOARD} 3s"));
    let mut around = Around::of(7, &settings);
    for member in 3..=7 {
        // They keep their seat and are dealt no cards.
        around.close(member);
    }
    crate::tests::support::deal_next([cards], 1);
    around.pass(6_000);
    let state = around.told(1);
    assert_eq!((state.seats.len(), state.players().len()), (7, 2));
    all_in(&mut around);
    around.open(9);
    let seats = |around: &Around, member| {
        let all = below(around.page(member), "table").into_iter();
        let nodes = all.map(|at| &around.page(member).nodes()[at]);
        nodes
            .filter(|node| node.key.starts_with("seat ") && !node.key.contains('.'))
            .count()
    };
    while is_on_its_way(&around, 9) {
        assert_eq!(seats(&around, 9), 7);
        around.pass(200);
    }
    assert_eq!(seats(&around, 9), 9);
    around.size(9, SMALL);
    assert!(
        !around
            .page(9)
            .nodes()
            .iter()
            .any(|node| matches!(node.element, Any::Icon(_)))
    );
}
