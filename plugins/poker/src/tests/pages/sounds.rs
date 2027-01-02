//! What one hears at the table, and when.

use parties_plugin::testing::TestPage;
use poker_rules::Card;

use super::room::Around;
use crate::tests::support::{deal_next, deck, number};

const CARD: &str = "sounds/card.wav";
const CHIPS: &str = "sounds/chips.wav";
const TURN: &str = "sounds/turn.wav";

/// Two pairs for the seat 0, which deals, against two pairs of less.
fn cards() -> [Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c 3s")
}

/// What this page plays from now on for so long, each with its moment.
fn hears(around: &mut Around, member: u64, ms: u64) -> Vec<(u64, String)> {
    let mut heard = Vec::new();
    for at in 0..=ms {
        let cues = around.at(member, TestPage::cues);
        heard.extend(cues.into_iter().map(|cue| (at, cue)));
        if at < ms {
            around.pass(1);
        }
    }
    heard
}

fn is(heard: &[(u64, String)], expected: &[(u64, &str)]) {
    let heard: Vec<_> = heard.iter().map(|(at, cue)| (*at, cue.as_str())).collect();
    assert_eq!(heard, expected);
}

/// A table of two where the first is next, and nothing is left to hear.
fn two(settings: &[(&str, parties_plugin::server::Value)]) -> Around {
    let mut around = Around::dealt(2, cards(), settings);
    for member in [1, 2] {
        hears(&mut around, member, 1_000);
    }
    around
}

#[test]
fn a_round_of_cards_is_one_sound_and_comes_with_its_first() {
    let mut around = Around::dealt(3, cards(), &[]);
    // The seat after the blinds is next, which is the first.
    is(&hears(&mut around, 2, 1_500), &[(0, CARD), (210, CARD)]);
    let mut around = Around::dealt(3, cards(), &[]);
    is(
        &hears(&mut around, 1, 1_500),
        &[(0, TURN), (0, CARD), (210, CARD)],
    );
}

/// The chips of a bet, the three cards once they begin to move, and the pot.
#[test]
fn a_hand_is_heard_as_it_is_seen() {
    let mut around = two(&[]);
    around.press(1, "call");
    is(&hears(&mut around, 2, 1_500), &[(0, TURN), (0, CHIPS)]);
    // Who acted hears their own chips, and nothing of the turn that is over.
    is(&hears(&mut around, 1, 1_500), &[(0, CHIPS)]);
    around.press(2, "check");
    let flop = hears(&mut around, 2, 1_500);
    is(&flop, &[(0, TURN), (260, CARD)]);
    around.press(2, "check");
    hears(&mut around, 1, 1_500);
    around.press(1, "fold");
    // The cards are up for a moment before the pot goes.
    is(&hears(&mut around, 2, 3_000), &[(600, CHIPS)]);
}

/// A page that is opened in the middle of a turn says so once. What else there
/// is to see lay there before.
#[test]
fn a_page_that_is_opened_hears_its_turn_and_nothing_of_before() {
    let mut around = two(&[]);
    around.open(1);
    is(&hears(&mut around, 1, 1_500), &[(0, TURN)]);
    // Also where something new is told of the same turn.
    around.open(3);
    around.at(1, |page| page.change(|context| context.dark = false));
    is(&hears(&mut around, 1, 1_500), &[]);
    is(&hears(&mut around, 3, 1_500), &[]);
    around.press(1, "call");
    around.press(2, "check");
    hears(&mut around, 1, 1_500);
    // The next turn is another one.
    around.press(2, "check");
    is(&hears(&mut around, 1, 100), &[(0, TURN)]);
}

/// Nobody can bet any more: the cards are heard as they come, and the chips of
/// the pot not before the page says who won.
#[test]
fn nothing_that_is_heard_tells_the_end_before_the_page() {
    let settings = [("stack", number(200))];
    let mut around = two(&settings);
    around.press(1, "amount all");
    around.press(1, "raise");
    hears(&mut around, 2, 1_000);
    around.press(2, "call");
    let mut heard = Vec::new();
    for at in 0..8_000 {
        let tells = around.page(2).look(|page, _| page.tells_the_result());
        let cues = around.at(2, TestPage::cues).into_iter();
        heard.extend(cues.map(|cue| (at, cue, tells)));
        around.pass(1);
    }
    let of = |name: &str, tells: bool| {
        let same = heard
            .iter()
            .filter(|(_, cue, told)| cue == name && *told == tells);
        same.map(|(at, ..)| *at).collect::<Vec<_>>()
    };
    // That of the call, then the flop, the turn and the river.
    assert_eq!(of(CHIPS, false), [0]);
    assert_eq!(of(CARD, false), [460, 1_460, 2_460]);
    assert_eq!((of(CHIPS, true), of(CARD, true)), (vec![4_060], vec![]));

    // Who comes while the river is on its way hears what comes after that.
    let mut around = two(&settings);
    around.press(1, "amount all");
    around.press(1, "raise");
    around.press(2, "call");
    around.pass(2_500);
    around.open(3);
    is(&hears(&mut around, 3, 4_000), &[(1_560, CHIPS)]);
}

/// Who wants nothing to move hears what happened with the result.
#[test]
fn without_motion_the_sounds_come_at_once() {
    let settings = [("stack", number(200))];
    let mut around = two(&settings);
    around.at(2, |page| page.change(|context| context.still = true));
    around.press(1, "amount all");
    around.press(1, "raise");
    is(&hears(&mut around, 2, 1_500), &[(0, TURN), (0, CHIPS)]);
    around.press(2, "call");
    assert!(around.reads(2, "Ada wins 400."));
    is(&hears(&mut around, 2, 6_000), &[(0, CHIPS), (0, CARD)]);
    // And when they say so while something is on its way.
    let mut around = Around::dealt(3, cards(), &[]);
    is(&hears(&mut around, 2, 10), &[(0, CARD)]);
    around.at(2, |page| page.change(|context| context.still = true));
    is(&hears(&mut around, 2, 1_500), &[(0, CARD)]);
}

/// Of a page nobody sees only the turn is heard.
#[test]
fn who_does_not_look_hears_only_their_turn() {
    deal_next([cards()], 1);
    let mut around = Around::of(2, &[]);
    for member in [1, 2] {
        around.at(member, |page| page.change(|context| context.seen = false));
    }
    around.pass(5_000);
    is(&hears(&mut around, 1, 1_000), &[(0, TURN)]);
    is(&hears(&mut around, 2, 0), &[]);
    around.press(1, "call");
    is(&hears(&mut around, 2, 1_500), &[(0, TURN)]);
    // Their next turn comes soon, and a client plays one in ten seconds. It is
    // asked again and again until it does.
    around.press(2, "check");
    let heard = hears(&mut around, 2, 12_000);
    let [(at, _)] = heard[..] else {
        panic!("one sound, and not {heard:?}");
    };
    assert!((8_500..8_750).contains(&at), "{at}");
    is(&heard, &[(at, TURN)]);
    // Back in front of it they hear all of it.
    around.at(2, |page| page.change(|context| context.seen = true));
    around.press(2, "check");
    around.press(1, "check");
    is(&hears(&mut around, 2, 1_500), &[(0, TURN), (0, CARD)]);
}

/// A page that looks as before is not made anew for what is heard.
#[test]
fn a_turn_that_is_asked_for_again_makes_no_new_page() {
    deal_next([cards()], 1);
    let mut around = Around::of(2, &[]);
    around.at(2, |page| page.change(|context| context.seen = false));
    around.pass(5_000);
    around.press(1, "call");
    hears(&mut around, 2, 1_500);
    around.press(2, "check");
    // All that moved is at its place. The turn is heard seven seconds later.
    hears(&mut around, 2, 1_500);
    let made = around.page(2).nodes().to_vec();
    // The one before is kept until the next one is there, so each lies elsewhere.
    let place = around.page(2).nodes().as_ptr();
    let mut heard = Vec::new();
    for _ in 0..8_000 {
        around.pass(1);
        assert_eq!(around.page(2).nodes().as_ptr(), place);
        heard.extend(around.at(2, TestPage::cues));
    }
    assert_eq!(heard, [TURN]);
    // It is the page one would make now.
    around.at(2, |page| page.change(|_| {}));
    assert_ne!(around.page(2).nodes().as_ptr(), place);
    assert_eq!(format!("{:?}", around.page(2).nodes()), format!("{made:?}"));
}
