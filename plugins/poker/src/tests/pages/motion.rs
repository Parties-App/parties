//! What moves, and that everything is where it belongs when it has.

use parties_plugin::client::Any;
use parties_plugin::client::build::{Curve, Length, Place};
use parties_plugin::testing::TestPage;
use poker_rules::{Card, Ending, Event, Stage};

use super::belongs::{grouped, holds};
use super::cards::{card, keys};
use super::room::{Around, WIDE};
use super::scene::scene;
use crate::page::Page;
use crate::talk::State;
use crate::tests::support::{deal_next, deck, number};

/// Everything that moves on a page, by its key.
#[derive(Debug, PartialEq)]
struct Moves {
    key: String,
    to: (f32, f32),
    from: Option<(f32, f32)>,
    ms: u16,
    after: u16,
}

fn at(place: &Place) -> (f32, f32) {
    (place.x, place.y)
}

fn moving(page: &TestPage<Page>, what: &str) -> Vec<Moves> {
    let nodes = page
        .nodes()
        .iter()
        .filter(|node| node.key.starts_with(what));
    let moving = nodes.filter_map(|node| {
        let style = &node.style;
        let motion = style.motion.as_ref()?;
        let from = style.entrance.as_ref().and_then(|from| from.place.as_ref());
        Some(Moves {
            key: node.key.clone(),
            to: at(style.place.as_ref().expect("it is in the scene")),
            from: from.map(at),
            ms: motion.ms,
            after: motion.delay_ms,
        })
    });
    moving.collect()
}

fn number_of(page: &TestPage<Page>, key: &str) -> Option<String> {
    let mut nodes = page.nodes().iter();
    let node = nodes.find(|node| node.key == key)?;
    Some(match (&node.name, &node.element) {
        (Some(name), _) if key == "pot" => super::english::say(name),
        (_, Any::Text(label)) => super::english::say(&label.text),
        other => panic!("{other:?}"),
    })
}

/// Two pairs for the seat 0, which deals, against two pairs of less.
fn cards() -> [Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c 3s")
}

/// The first hand is dealt just now.
fn dealt(players: u64) -> Around {
    Around::dealt(players, cards(), &[])
}

const TOP: (f32, f32) = (422.0, 28.0);

#[test]
fn the_cards_are_dealt_one_after_the_other_from_the_upper_side() {
    let around = dealt(3);
    for member in 1..=3 {
        let page = around.page(member);
        let cards = moving(page, "card ");
        assert_eq!(cards.len(), 6);
        // From the left of the dealer, one round after the other.
        let mut dealt: Vec<_> = cards.iter().map(|card| (card.after, &card.key)).collect();
        dealt.sort_unstable();
        let order: Vec<&str> = dealt
            .iter()
            .map(|(_, key)| {
                key.split_once(' ')
                    .and_then(|(_, rest)| rest.split_once(' '))
                    .expect("a card")
                    .1
            })
            .collect();
        assert_eq!(order, ["1 0", "2 0", "0 0", "1 1", "2 1", "0 1"]);
        for (nth, (after, _)) in dealt.iter().enumerate() {
            assert_eq!(usize::from(*after), nth * 70);
        }
        for card in &cards {
            assert_eq!((card.from, card.ms), (Some(TOP), 220));
            assert_ne!(card.to, TOP);
            let style = &page.node(&card.key).style;
            // One that waits is not to be seen, and goes a little too far.
            assert_eq!(style.entrance.as_ref().map(|from| from.opacity), Some(0.0));
            assert_eq!(
                style.motion.as_ref().map(|one| one.curve),
                Some(Curve::Settle)
            );
        }
    }
}

/// What comes flying lies below what can be pressed.
#[test]
fn nothing_that_moves_lies_over_a_button() {
    let mut around = Around::of(3, &[]);
    around.open(9);
    deal_next([cards()], 1);
    around.pass(5_000);
    let page = around.page(9);
    let above = |what: &str| {
        let nodes = page
            .nodes()
            .iter()
            .filter(|node| node.key.starts_with(what));
        let places = nodes.filter_map(|node| node.style.place.as_ref());
        places.map(|place| place.above).collect::<Vec<_>>()
    };
    assert_eq!(moving(page, "card ").len(), 6);
    let free = (3..6).map(|seat| above(&format!("seat {seat}"))[0]).min();
    let flies = above("card ").into_iter().chain(above("pile ")).max();
    assert!(free > flies, "{free:?} {flies:?}");
}

/// Half a second after it was dealt somebody acts. What was on its way stays
/// under its key and goes to the same place, so the client goes on with it.
#[test]
fn what_happens_meanwhile_does_not_deal_again() {
    let mut around = dealt(3);
    let before = moving(around.page(2), "card ");
    around.pass(300);
    around.press(1, "call");
    let page = around.page(2);
    assert_eq!(moving(page, "card "), []);
    for card in before {
        let place = page.node(&card.key).style.place.as_ref();
        assert_eq!(place.map(at), Some(card.to));
    }
}

#[test]
fn a_bet_goes_from_the_plate_to_its_place() {
    let mut around = dealt(3);
    around.comes_to_rest(2);
    around.press(1, "call");
    let page = around.page(2);
    let piles = moving(page, "pile ");
    let [pile] = &piles[..] else {
        panic!("{piles:?}")
    };
    // The seat 1 is at the lower side, and the seat 0 comes last of six.
    let seat = scene(WIDE, 3, true).expect("a scene").seats[5];
    assert_eq!(pile.ms, 200);
    let plate = seat.at.1 + 54.0;
    let from = pile.from.expect("it comes from the plate");
    assert_eq!((from.0, pile.to.0), (seat.at.0, seat.bet.0));
    assert!((plate - 40.0..plate).contains(&from.1), "{from:?}");
    assert_eq!(number_of(page, "bet 0").as_deref(), Some("20"));
    around.pass(200);
    assert!(holds(around.page(2), WIDE));
    assert_eq!(moving(around.page(2), "pile "), []);
}

/// Of a raise the chips go on top of those that lie there, and those go when
/// they have come.
#[test]
fn what_lay_there_stays_until_the_raise_has_come() {
    let mut around = dealt(3);
    around.comes_to_rest(1);
    let piles = |around: &Around| {
        let nodes = around.page(1).nodes().iter();
        let keys = nodes.filter(|node| node.key.starts_with("pile "));
        keys.map(|node| node.key.clone()).collect::<Vec<_>>()
    };
    let before = piles(&around);
    around.presses(&[(1, "fold")]);
    around.press(2, "raise");
    let now = piles(&around);
    assert_eq!(now.len(), 3);
    assert!(before.iter().all(|pile| now.contains(pile)));
    around.pass(200);
    let after = piles(&around);
    assert_eq!(after.len(), 2);
    let came = after.iter().filter(|pile| !before.contains(pile));
    assert_eq!(came.count(), 1, "in the place of the one of before");
    assert!(holds(around.page(1), WIDE));
}

#[test]
fn all_bets_go_into_the_pot_and_then_its_number_changes() {
    let mut around = dealt(2);
    around.comes_to_rest(1);
    around.press(1, "call");
    around.pass(200);
    let lying = |around: &Around| {
        let nodes = around.page(1).nodes().iter();
        let keys = nodes.filter(|node| node.key.starts_with("pile "));
        keys.map(|node| node.key.clone()).collect::<Vec<_>>()
    };
    let before = lying(&around);
    around.press(2, "check");
    let page = around.page(1);
    let piles = moving(page, "pile ");
    let keys: Vec<_> = piles.iter().map(|pile| pile.key.clone()).collect();
    assert_eq!(keys, before, "the same that lay before the seats");
    let pot = scene(WIDE, 2, true).expect("a scene").pot;
    for pile in &piles {
        assert_eq!((pile.to.0, pile.ms, pile.from), (pot.0, 260, None));
    }
    assert_eq!(number_of(page, "pot"), None, "nothing is in it yet");
    assert_eq!(number_of(page, "bet 0"), None);
    assert_eq!(moving(page, "board "), [], "the cards wait for it");

    around.pass(260);
    let page = around.page(1);
    assert_eq!(number_of(page, "pot").as_deref(), Some("Pot, 40"));
    assert_eq!(lying(&around), Vec::<String>::new());
    let cards = moving(around.page(1), "board ");
    assert_eq!(cards.len(), 3);
    for (nth, card) in (0_u16..).zip(&cards) {
        assert_eq!((card.from, card.ms, card.after), (Some(TOP), 260, nth * 70));
    }
    around.comes_to_rest(1);
    assert!(holds(around.page(1), WIDE));
}

/// One has less than the others and is in with all of it: there are two pots,
/// and the page has one number for both.
#[test]
fn all_pots_are_one_number() {
    let mut around = dealt(3);
    around.at(1, |page| page.slide("slider", 500.0));
    around.presses(&[(1, "raise"), (2, "call"), (3, "fold")]);
    around.pass(1_000);
    around.presses(&[(2, "amount half"), (2, "raise"), (1, "fold")]);
    around.pass(20_000);
    let chips: Vec<u64> = around.told(1).seats.iter().map(|one| one.chips).collect();
    assert_eq!(chips, [1_480, 2_520, 1_970], "the second hand is dealt");
    around.at(2, |page| page.slide("slider", 1_600.0));
    around.presses(&[(2, "raise"), (3, "call"), (1, "call")]);
    around.comes_to_rest(1);
    let table = around.told(1).hand.expect("a hand").seen.table;
    assert_eq!(table.pots.len(), 2);
    assert_eq!(
        number_of(around.page(1), "pot").as_deref(),
        Some("Pot, 4,700")
    );
    assert!(holds(around.page(1), WIDE));
}

#[test]
fn what_nobody_called_goes_back() {
    let settings = [("stack", number(1_000))];
    let mut around = Around::dealt(3, cards(), &settings);
    around.comes_to_rest(1);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "fold")]);
    around.press(3, "fold");
    let page = around.page(1);
    // All but the big blind comes back, and that and the two others go on.
    let piles = moving(page, "pile ");
    let [back] = &piles[..] else {
        panic!("{piles:?}")
    };
    assert_eq!(back.ms, 200);
    let bet = scene(WIDE, 3, true).expect("a scene").seats[0].bet;
    assert_eq!(back.from.map(|from| from.0), Some(bet.0));
    assert_eq!(number_of(page, "bet 0").as_deref(), Some("10"));
    around.comes_to_rest(1);
    assert!(holds(around.page(1), WIDE));
}

/// Nobody can bet any more: the cards come street by street, and until the last
/// of them nobody is told who won.
#[test]
fn the_cards_decide_before_the_result_is_told() {
    let settings = [("stack", number(200))];
    let mut around = Around::dealt(2, cards(), &settings);
    around.comes_to_rest(1);
    around.presses(&[(1, "amount all"), (1, "raise")]);
    around.press(2, "call");
    around.pass(200);
    let boards = |around: &Around| keys(around.page(1), "board ").len();
    let secret = |around: &Around| {
        let bar = around.bar(1);
        assert_eq!(bar, ["The cards decide."], "{bar:?}");
        assert_eq!(around.seat(1, 0), "Ada, 0 chips, dealer, all in");
        assert_eq!(around.seat(1, 1), "Ben, 0 chips, all in");
        let page = around.page(1);
        let cards = keys(page, "card ").into_iter();
        let others: Vec<_> = cards.filter(|key| key.contains(" 1 ")).collect();
        assert_eq!(others.len(), 2);
        assert!(others.iter().all(|key| page.node(key).name.is_none()));
        let read = around.read(1).join("|");
        assert!(!read.contains("win") && !read.contains("pair"), "{read}");
    };
    around.press(1, "open session");
    around.pass(260);
    for cards in [3, 4, 5] {
        for _ in 0..2 {
            assert_eq!(boards(&around), cards);
            secret(&around);
            let balance = around
                .read(1)
                .into_iter()
                .find(|one| one.starts_with("Ada, "));
            assert_eq!(balance.as_deref(), Some("Ada, 0 chips, dealer, all in"));
            assert!(around.reads(1, "Ada, 0"), "nor does the session tell");
            around.pass(500);
        }
    }
    assert!(around.reads(1, "You win 400."));
    assert_eq!(around.seat(1, 0), "Ada, 0 chips, dealer, won 400");
    around.comes_to_rest(1);
    assert_eq!(around.seat(1, 0), "Ada, 400 chips, dealer, won 400");
    assert!(around.reads(1, "Ada, +200") && around.reads(1, "Ben, \u{2212}200"));
    assert!(holds(around.page(1), WIDE));
}

/// To the showdown, with nobody betting.
fn to_the_showdown(around: &mut Around) {
    around.comes_to_rest(1);
    around.presses(&[(1, "call"), (2, "check")]);
    for _ in 0..3 {
        around.pass(1_000);
        around.press(2, "check");
        around.pass(300);
        around.press(1, "check");
    }
}

#[test]
fn what_counts_rises_at_the_showdown_and_the_rest_falls() {
    let mut around = dealt(2);
    to_the_showdown(&mut around);
    let page = around.page(2);
    let all: Vec<_> = moving(page, "board ")
        .into_iter()
        .chain(moving(page, "card "))
        .collect();
    assert_eq!(all.len(), 9);
    let board = scene(WIDE, 2, true).expect("a scene").board[0].1;
    let mut rises = Vec::new();
    for moved in &all {
        let drawn = card(page, &moved.key);
        let (picture, counts) = (&drawn.picture, drawn.has_line);
        // Queens and nines, with the four.
        let expected = ["qd", "9s", "4h", "qh", "9c"]
            .iter()
            .any(|one| picture.contains(one));
        assert_eq!(counts, expected, "{picture}");
        assert_eq!((moved.ms, moved.from), (260, None));
        assert_eq!(drawn.is_pale, !counts);
        if moved.key.starts_with("board ") {
            assert_eq!(moved.to.1, if counts { board - 8.0 } else { board + 6.0 });
        }
        if counts {
            rises.push(moved.after);
        } else {
            assert_eq!(moved.after, 0);
        }
    }
    rises.sort_unstable();
    assert_eq!(rises, [0, 60, 120, 180, 240]);
}

#[test]
fn the_pot_goes_to_the_winner_after_the_cards_were_seen() {
    let mut around = dealt(2);
    to_the_showdown(&mut around);
    assert_eq!(number_of(around.page(2), "pot").as_deref(), Some("Pot, 40"));
    assert_eq!(moving(around.page(2), "pile "), []);
    around.pass(599);
    assert_eq!(moving(around.page(2), "pile "), []);
    around.pass(1);
    let page = around.page(2);
    let piles = moving(page, "pile ");
    let [pile] = &piles[..] else {
        panic!("{piles:?}")
    };
    let scene = scene(WIDE, 2, true).expect("a scene");
    assert_eq!(pile.ms, 320);
    assert_eq!(pile.from.map(|from| from.0), Some(scene.pot.0));
    assert_eq!(pile.to.0, scene.seats[5].at.0);
    assert_eq!(number_of(page, "pot"), None);
    assert_eq!(around.seat(2, 0), "Ada, 1,980 chips, dealer, won 40");
    around.pass(320);
    assert_eq!(around.seat(2, 0), "Ada, 2,020 chips, dealer, won 40");
    assert!(holds(around.page(2), WIDE));
}

/// A page whose user wants nothing to move has everything at its place at once,
/// and so has one that is opened when nothing is on its way.
#[test]
fn without_motion_all_is_there_at_once() {
    let settings = [("stack", number(200))];
    let mut around = Around::dealt(2, cards(), &settings);
    around.open(5);
    assert!(holds(around.page(5), WIDE));
    around.at(2, |page| page.change(|context| context.still = true));
    assert!(holds(around.page(2), WIDE), "what moved is there");
    around.comes_to_rest(1);
    around.presses(&[(1, "amount all"), (1, "raise")]);
    assert!(holds(around.page(2), WIDE));
    around.press(2, "call");
    assert!(holds(around.page(2), WIDE));
    assert!(around.reads(2, "Ada wins 400."));
    assert!(
        !around.reads(1, "You win 400."),
        "where it moves it is told later"
    );
}

/// What took too long to come is not shown from its beginning.
#[test]
fn what_is_long_over_is_not_shown() {
    let mut around = dealt(2);
    let state = around.told(1);
    let mut page: TestPage<Page> = TestPage::new(1);
    page.hear(&state);
    around.comes_to_rest(1);
    around.presses(&[(1, "call")]);
    around.press(2, "check");
    let last = around.told(1);
    let mut all = last.clone();
    let hand = all.hand.as_mut().expect("a hand");
    let once = hand.seen.events.clone();
    for _ in 0..40 {
        hand.seen.events.extend(once.clone());
    }
    page.hear(&all);
    let busy = page.look(|page, client| page.busy_ms(client.now()));
    assert!((1..=1_900).contains(&busy), "{busy}");
    page.pass(busy);
    assert!(holds(&page, WIDE), "and it ends as the state says");
}

/// However much there is to show of an end, its last is there for a second and a
/// half before the next hand can begin.
#[test]
fn the_result_can_be_read() {
    let mut around = dealt(2);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call")]);
    let mut state = around.told(1);
    let mut page: TestPage<Page> = TestPage::new(1);
    page.pass(1);
    let hand = state.hand.as_mut().expect("a hand");
    hand.time.start_ms = page.look(|_, client| client.now());
    for time in [2_000, 3_000, 4_500, 8_000] {
        let hand = state.hand.as_mut().expect("a hand");
        hand.time.end_ms = hand.time.start_ms + time;
        let mut page: TestPage<Page> = TestPage::new(1);
        page.pass(1);
        page.hear(&state);
        let busy = page.look(|page, client| page.busy_ms(client.now()));
        assert!(busy > 0 && busy + 1_500 <= time, "{busy} of {time}");
    }
}

/// The page of the first of two who were dealt cards, told something else than
/// the server part said.
fn told(change: impl FnOnce(&mut State)) -> TestPage<Page> {
    let mut state = dealt(2).told(1);
    change(&mut state);
    let mut page = TestPage::new(1);
    page.hear(&state);
    page.pass(3_000);
    page
}

#[test]
fn of_a_hand_that_is_given_up_the_cards_of_others_go() {
    let page = told(|state| {
        let hand = state.hand.as_mut().expect("a hand");
        hand.seen.table.stage = Stage::Over(Ending::BrokenOff);
        hand.seen.events = vec![Event::BrokenOff];
    });
    let cards = keys(&page, "card ");
    let keys: Vec<_> = cards.iter().map(|key| key.rsplit(' ').nth(1)).collect();
    assert_eq!(keys, [Some("0"); 2], "only the own ones are left");
    assert!(page.texts().iter().any(|text| text == "broken-off"));
}

/// The blinds grow while a hand is played: those of the hand are what its chips
/// are measured by.
#[test]
fn a_pile_is_as_large_as_its_hand_began() {
    let pictures = |page: &TestPage<Page>| {
        let nodes = page
            .nodes()
            .iter()
            .filter(|node| node.key.starts_with("pile "));
        let pictures = nodes.map(|node| format!("{:?}", node.element));
        pictures.collect::<Vec<_>>()
    };
    let before = pictures(&told(|_| {}));
    let after = pictures(&told(|state| state.terms.blinds.big = 1));
    assert!(
        before.len() == 2 && before == after,
        "{before:?}, {after:?}"
    );
}

/// The largest pile has the room for it in the pot alone.
#[test]
fn a_bet_is_drawn_smaller_than_the_pot() {
    let mut around = dealt(3);
    around.comes_to_rest(1);
    around.presses(&[(1, "amount all"), (1, "raise")]);
    let wide = |around: &Around, key: &str| {
        let nodes = around.page(1).nodes().iter();
        let of_chips = nodes.filter(|node| node.key.starts_with(key));
        let wide = of_chips.map(|node| match node.style.width {
            Length::Pixels(wide) => wide as u32,
            ref other => panic!("{other:?}"),
        });
        wide.max()
    };
    assert_eq!(wide(&around, "pile "), Some(60));
    around.presses(&[(2, "call"), (3, "fold")]);
    around.pass(600);
    assert_eq!(wide(&around, "pot chips"), Some(90));
}

#[test]
fn amounts_are_written_in_groups() {
    for (chips, text) in [
        (0, "0"),
        (999, "999"),
        (1_000, "1,000"),
        (1_234_567, "1,234,567"),
    ] {
        assert_eq!(grouped(chips), text);
    }
}
