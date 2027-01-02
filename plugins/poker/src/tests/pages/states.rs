//! What a seat shows and what the bar says, in every state there is.

use parties_plugin::client::Any;
use parties_plugin::client::build::{Color, rgb};
use parties_plugin::server::Value;

use super::cards::{card, keys};
use super::english::say;
use super::room::{Around, SMALL, UPRIGHT, below, name};
use crate::page::names::fitting;
use crate::table::{PAUSE_MS, SEAT_KEPT_MS};
use crate::tests::support::{deck, number};

const TURN: fn() -> Color = || rgb(0xFF, 0xC5, 0x34);
const WON: fn() -> Color = || rgb(0x8F, 0xE3, 0xB6);

/// Two pairs for the seat 0, which deals, against a pair for the seat 1.
fn two_hands() -> [poker_rules::Card; 52] {
    deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As")
}

/// The texts in a seat.
fn in_seat(around: &Around, member: u64, seat: u8) -> Vec<String> {
    let page = around.page(member);
    let texts = below(page, &format!("seat {seat}")).into_iter();
    let texts = texts.filter_map(|at| match &page.nodes()[at].element {
        Any::Text(label) => Some(super::english::say(&label.text)),
        _ => None,
    });
    texts.collect()
}

/// How much is seen of the picture in a seat.
fn picture(around: &Around, member: u64, seat: u8) -> f32 {
    let page = around.page(member);
    let mut all = below(page, &format!("seat {seat}")).into_iter();
    let at = all.find(|at| matches!(page.nodes()[*at].element, Any::Avatar(_)));
    page.nodes()[at.expect("a picture")].style.opacity
}

fn has_ring(around: &Around, member: u64, seat: u8) -> bool {
    let page = around.page(member);
    let mut all = below(page, &format!("seat {seat}")).into_iter();
    all.any(|at| matches!(page.nodes()[at].element, Any::Progress(_)))
}

fn cards(around: &Around, member: u64, seat: u8) -> usize {
    let cards = keys(around.page(member), "card ").into_iter();
    let of_seat = format!(" {seat} ");
    cards.filter(|key| key.contains(&of_seat)).count()
}

/// A colour that is somewhere in a seat: of a line or of a text.
fn has_color(around: &Around, member: u64, seat: u8, color: Color) -> bool {
    let page = around.page(member);
    let mut all = below(page, &format!("seat {seat}")).into_iter();
    all.any(|at| {
        let style = &page.nodes()[at].style;
        [style.border, style.ink].contains(&Some(color))
    })
}

#[test]
fn whoever_is_next_has_the_ring_and_whoever_folded_no_cards() {
    let mut around = Around::dealt(3, two_hands(), &[]);
    // Of three the one left of the blinds begins, who deals.
    assert_eq!(around.seat(2, 0), "Ada, 2,000 chips, dealer, next");
    assert_eq!(around.seat(2, 2), "Cleo, 1,980 chips, bet 20");
    assert!(has_ring(&around, 2, 0) && !has_ring(&around, 2, 1));
    assert_eq!((cards(&around, 2, 0), picture(&around, 2, 0)), (2, 1.0));

    around.press(1, "fold");
    assert_eq!(around.seat(2, 0), "Ada, 2,000 chips, dealer, folded");
    assert_eq!(in_seat(&around, 2, 0), ["Folded", "Ada", "2,000"]);
    assert_eq!((cards(&around, 2, 0), picture(&around, 2, 0)), (0, 0.28));
    assert!(has_ring(&around, 2, 1) && !has_ring(&around, 2, 0));
    // One's own cards stay to be looked at, paler.
    assert_eq!(cards(&around, 1, 0), 2);
    let hand = around.told(1).turn.hand;
    let own = [0, 1].map(|nth| card(around.page(1), &format!("card {hand} 0 {nth}")));
    assert!(own.iter().all(|card| card.is_pale));
}

#[test]
fn whoever_is_all_in_says_so_in_place_of_the_chips() {
    let mut around = Around::dealt(3, two_hands(), &[]);
    around.press(1, "amount all");
    around.press(1, "raise");
    assert_eq!(around.seat(2, 0), "Ada, 0 chips, bet 2,000, dealer, all in");
    assert_eq!(in_seat(&around, 2, 0), ["Ada", "All in"]);
    assert!(has_color(&around, 2, 0, TURN()));
    assert_eq!(
        around.bar(1),
        [
            "You are all in.",
            "Ben has 0:30 to call with the last 1,990, or to fold. Then the cards decide.",
        ]
    );
    around.pass(1_000);
    assert!(around.bar(1)[1].starts_with("Ben has 0:29 to call"));
    around.press(2, "fold");
    around.pass(1_000);
    assert!(around.bar(1)[1].starts_with("Cleo has 0:29 to call with the last 1,980,"));
}

#[test]
fn who_has_more_calls_a_part_of_it() {
    let mut around = Around::of(3, &[]);
    // The one with less goes all in.
    around.pass(PAUSE_MS);
    around.presses(&[(1, "fold"), (2, "fold")]);
    around.pass(20_000);
    let chips: Vec<u64> = around.told(1).seats.iter().map(|one| one.chips).collect();
    assert_eq!(chips, [1_980, 1_990, 2_000], "the second hand is dealt");
    around.presses(&[(2, "amount all"), (2, "raise")]);
    assert_eq!(
        around.bar(2)[1],
        "Cleo has 0:30 to call 1,980, or to fold. Then the cards decide."
    );
    around.press(3, "fold");
    assert_eq!(
        around.bar(2)[1],
        "Ada has 0:30 to call 1,970, or to fold. Then the cards decide."
    );
}

#[test]
fn whoever_lost_the_connection_is_away_and_the_seat_is_kept() {
    let mut around = Around::dealt(3, two_hands(), &[]);
    around.close(3);
    around.pass(1_000);
    assert_eq!(around.seat(1, 2), "Cleo, 1,980 chips, bet 20, away");
    assert_eq!(in_seat(&around, 1, 2), ["Cleo", "Away"]);
    assert_eq!(picture(&around, 1, 2), 0.28);
    let page = around.page(1);
    let clocks = below(page, "seat 2").into_iter();
    let clocks = clocks.filter(|at| matches!(page.nodes()[*at].element, Any::Clock(_)));
    assert_eq!(clocks.count(), 1, "how long it is kept");

    around.press(1, "fold");
    let lost = "Cleo lost the connection. The seat and its chips are kept for 4:59.";
    assert_eq!(around.bar(1), ["Ben is next.", lost]);
    around.pass(1_000);
    assert!(around.bar(1)[1].ends_with("kept for 4:58."));
}

/// Of two who are gone the one whose seat is free first is waited for.
#[test]
fn of_two_who_are_gone_the_first_is_named() {
    for (first, second, name) in [(2, 3, "Ben"), (3, 2, "Cleo")] {
        let mut around = Around::dealt(3, two_hands(), &[]);
        around.close(first);
        around.pass(20_000);
        around.close(second);
        around.press(1, "call");
        let bar = around.bar(1).join(" ");
        let says = format!("{name} lost the connection.");
        assert!(bar.contains(&says), "{bar}");
    }
}

#[test]
fn whoever_let_two_turns_pass_says_that_they_are_here() {
    let mut around = Around::dealt(2, two_hands(), &[]);
    around.pass(150_000);
    // The one of them was asked twice, and has the page open all the time.
    let away = around
        .told(1)
        .seats
        .iter()
        .position(|one| one.away.is_some());
    let member = away.expect("somebody is away") as u64 + 1;
    let bar = around.bar(member);
    assert_eq!(bar[0], "You are away.");
    assert!(bar[1].starts_with("You get no cards until you are back. Your seat and your chips"));
    assert_eq!(bar[2..], ["Leave the table", "I am here"]);
    around.press(member, "back");
    assert_ne!(around.bar(member)[0], "You are away.");
}

#[test]
fn what_is_won_is_told_when_the_cards_are_up() {
    let mut around = Around::dealt(2, two_hands(), &[]);
    around.open(5);
    around.presses(&[(1, "call"), (2, "check"), (2, "check"), (1, "check")]);
    around.presses(&[(2, "check"), (1, "check"), (2, "check"), (1, "check")]);
    around.comes_to_rest(1);
    assert_eq!(around.seat(2, 0), "Ada, 2,020 chips, dealer, won 40");
    assert_eq!(in_seat(&around, 2, 0), ["Ada", "+40"]);
    assert!(has_color(&around, 2, 0, TURN()) && has_color(&around, 2, 0, WON()));
    assert!(!has_color(&around, 2, 1, TURN()) && !has_color(&around, 2, 1, WON()));

    let with = "Two pairs, queens and nines. The next hand starts in 0:05.";
    assert_eq!(around.bar(1), ["You win 40.", with]);
    assert_eq!(around.bar(2), ["Ada wins 40.", with]);
    assert_eq!(around.bar(5)[..2], ["Ada wins 40.", with]);
    assert_eq!(around.bar(5)[2..], ["Sit down"]);
    around.pass(1_000);
    assert!(around.bar(1)[1].ends_with("starts in 0:04."));
}

#[test]
fn a_pot_is_shared_by_two_or_by_more() {
    let board = "Ah Kh Qh Jh Th";
    let own = ["2c 3c", "2d 3d", "2s 3s"];
    for players in [2_u64, 3] {
        let mut around = Around::dealt(players, deck(&own[..players as usize], board), &[]);
        for _ in 0..4 {
            for _ in 0..players {
                let next = around.told(1).hand.and_then(|hand| hand.next());
                let Some(next) = next else { break };
                let is_call = around.words(next, "call").is_some();
                around.press(next, if is_call { "call" } else { "check" });
                around.pass(300);
            }
        }
        around.comes_to_rest(1);
        let with = "Straight flush. The next hand starts in 0:05.";
        let who = match players {
            2 => "Ben wins 20, Ada wins 20.",
            _ => "3 players win a part of the pot.",
        };
        assert_eq!(around.bar(1), [who, with]);
    }
}

#[test]
fn when_all_others_folded_nobody_hears_of_a_hand() {
    let mut around = Around::dealt(2, two_hands(), &[]);
    around.press(1, "fold");
    // There is nothing to wait for, though the chips are still on their way.
    let why = "Everybody else folded. The next hand starts in 0:05.";
    assert_eq!(around.bar(2), ["You win 20.", why]);
    assert_eq!(around.seat(1, 1), "Ben, 1,990 chips, won 20");
    around.comes_to_rest(2);
    let why = "Everybody else folded. The next hand starts in 0:04.";
    assert_eq!(around.bar(2), ["You win 20.", why]);
    assert_eq!(around.bar(1), ["Ben wins 20.", why]);
    // Ten of the blind came back to them.
    assert_eq!(around.seat(1, 1), "Ben, 2,010 chips, won 20");
}

/// The seat 0 loses all, or wins it.
fn ends(buy_in_again: bool) -> Around {
    let settings = [
        ("buy-in-again", Value::Toggle(buy_in_again)),
        ("stack", number(200)),
    ];
    let mut around = Around::dealt(2, two_hands(), &settings);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call")]);
    around
}

#[test]
fn whoever_is_out_of_chips_buys_in_again() {
    let mut around = ends(true);
    around.comes_to_rest(2);
    let bar = around.bar(2);
    assert_eq!(bar[0], "Ada wins 400.", "first what happened");
    assert_eq!(bar[2..], ["Leave the table", "Buy in for 200"]);
    around.pass(15_000);
    assert_eq!(around.seat(1, 1), "Ben, 0 chips");
    assert_eq!(in_seat(&around, 1, 1), ["Ben", "No chips", "5:00"]);
    let more = "Buy in again for 200. The balance of the session counts it. \
                Your seat is kept for 5:00 once the others play.";
    let does = ["Leave the table", "Buy in for 200"];
    assert_eq!(around.bar(2)[..2], ["You are out of chips.", more]);
    assert_eq!(around.bar(2)[2..], does);
    assert_eq!(around.bar(1)[0], "Waiting for players.");

    around.press(2, "buy in");
    assert!(around.bar(1)[0].starts_with("The next hand starts in 0:0"));
}

/// While others play the time runs.
#[test]
fn the_seat_of_who_has_no_chips_is_kept_for_a_time() {
    let mut around = Around::dealt(
        3,
        deck(&["Ah 3c", "5c 6c", "Qh 9c"], "Qd 9s 4h 2c As"),
        &[("stack", number(200))],
    );
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call"), (3, "fold")]);
    around.pass(16_000);
    let kept = around.told(2).seats[1].out.expect("they have none");
    assert_eq!(kept.paused_at_ms, None, "the others play on");
    assert_eq!(in_seat(&around, 1, 1), ["Ben", "No chips"]);
    let before = around.bar(2);
    around.pass(1_000);
    let bar = around.bar(2);
    for (bar, time) in [(before, "4:44"), (bar, "4:43")] {
        let more = format!(
            "Buy in again for 200. The balance of the session counts it. \
             Your seat is kept for {time}."
        );
        assert_eq!(bar[..2], ["You are out of chips.", &more]);
        assert_eq!(bar[2..], ["Leave the table", "Buy in for 200"]);
    }
}

#[test]
fn without_a_second_buy_in_the_game_ends() {
    let mut around = ends(false);
    around.pass(SEAT_KEPT_MS / 10);
    let all = "Play again, and everybody at the table gets 200. \
               The balance of the session goes on.";
    let does = ["Leave the table", "Play again"];
    let bar = around.bar(1);
    assert_eq!(
        bar[..2],
        [
            "The game is over.",
            &format!("You have all the chips. {all}")
        ]
    );
    assert_eq!(bar[2..], does);
    let bar = around.bar(2);
    assert_eq!(
        bar[..2],
        [
            "The game is over.",
            &format!("Ada has all the chips. {all}")
        ]
    );
    assert_eq!(bar[2..], does);
    around.open(3);
    assert_eq!(around.bar(3)[2], "Sit down", "somebody new plays on");

    // Who lost and stands up does not come back with nothing.
    around.press(2, "leave");
    around.press(3, "sit 2");
    around.pass(1_000);
    let bar = around.bar(2);
    let more = "The seats that are free are for those who have chips. You can stay and watch.";
    assert_eq!(bar, ["You are watching.", more]);
}

#[test]
fn who_has_lost_all_without_a_second_buy_in_watches() {
    let settings = [
        ("buy-in-again", Value::Toggle(false)),
        ("stack", number(200)),
    ];
    let cards = deck(&["Ah 3c", "5c 6c", "Qh 9c"], "Qd 9s 4h 2c As");
    let mut around = Around::dealt(3, cards, &settings);
    around.presses(&[(1, "amount all"), (1, "raise"), (2, "call"), (3, "fold")]);
    around.comes_to_rest(2);
    assert_eq!(around.bar(2)[0], "Ada wins 402.");
    assert_eq!(around.bar(2)[2..], ["Leave the table"]);
    around.pass(5_500);
    let bar = around.bar(2);
    assert_eq!(bar[0], "You are out of chips.");
    let more = "At this table nobody buys in a second time. You can stay and watch. \
                Your seat is kept for 4:51.";
    assert_eq!(bar[1..], [more, "Leave the table"]);
}

#[test]
fn the_table_says_who_is_there() {
    let mut around = Around::with(&[]);
    around.open(1);
    let open = "Two people are enough to start. Everybody gets 2,000 play chips; \
                they are worth nothing.";
    assert_eq!(around.bar(1), ["The table is open.", open, "Sit down"]);
    around.press(1, "sit down");
    let first = "The game starts when somebody sits down with you.";
    assert_eq!(
        around.bar(1),
        ["You are the first.", first, "Leave the table"]
    );
    around.open(2);
    let watches = |free: &str| format!("{free} Whoever sits down plays from the next hand on.");
    let eight = watches("Eight seats are free.");
    assert_eq!(around.bar(2), ["You are watching.", &eight, "Sit down"]);
    around.press(2, "sit down");
    assert_eq!(
        around.bar(2),
        ["The next hand starts in 0:05.", "Blinds 10 and 20"]
    );

    for member in 3..=8 {
        around.open(member);
        around.press(member, "sit down");
        around.pass(1_100);
    }
    around.open(10);
    let one = watches("One seat is free.");
    assert_eq!(around.bar(10), ["You are watching.", &one, "Sit down"]);
    around.press(10, "sit down");
    around.open(11);
    let none = "All nine seats are taken.";
    assert_eq!(around.bar(11), ["You are watching.", none]);
    assert_eq!(around.seat(10, 8), "Juno, 2,000 chips");
}

#[test]
fn whoever_leaves_in_a_hand_hears_that_it_ends_first() {
    let mut around = Around::dealt(3, two_hands(), &[]);
    around.press(2, "open session");
    around.press(2, "session leave");
    let more = "Your seat is free when this hand is over. Your chips are kept for the session.";
    assert_eq!(around.bar(2), ["You are leaving the table.", more]);
    assert!(around.words(2, "session leave").is_none(), "once is enough");
}

/// On the upright page the plate of the hand says what one's seat would.
#[test]
fn the_plate_of_the_hand_is_the_own_seat_where_there_is_none() {
    let mut around = Around::dealt(2, two_hands(), &[]);
    around.size(1, UPRIGHT);
    let page = around.page(1);
    assert_eq!(
        name(page, "seat 0"),
        "Ada, 1,990 chips, bet 10, dealer, next"
    );
    assert!(!has_ring(&around, 1, 0), "the bar shows the time");
    assert!(
        around.words(1, "own hand").is_none(),
        "the cards are on their way"
    );
    around.pass(1_000);
    assert_eq!(around.words(1, "own hand").as_deref(), Some("High card"));
}

/// Between the others in a row there is room for a word or a few figures, and
/// a number that is cut would say another amount.
#[test]
fn an_amount_without_room_is_in_thousands_and_never_more_than_it_is() {
    let wide = 1_000.0;
    let narrow = 40.0;
    for (sign, chips, width, words) in [
        ("", 1_234_567, wide, "1,234,567"),
        ("", 9_999, narrow, "9,999"),
        ("", 999, 0.0, "999"),
        ("", 1_990, 30.0, "1.9k"),
        ("", 10_000, narrow, "10k"),
        ("+", 12_390, narrow, "+12.3k"),
        ("", 99_999, narrow, "99.9k"),
        ("", 470_900, narrow, "470k"),
        ("", 1_290_000, narrow, "1.2m"),
        ("", 1_000_000_000, narrow, "1,000m"),
    ] {
        assert_eq!(say(&fitting(sign, chips, width)), words);
    }
}

/// Who folded in a row says so below the picture, and who is away without the
/// time, for which there is no room.
#[test]
fn a_row_says_one_word_of_whoever_does_not_play() {
    let mut around = Around::dealt(3, two_hands(), &[]);
    around.size(2, SMALL);
    around.press(1, "fold");
    assert_eq!(in_seat(&around, 2, 0), ["Ada", "Folded"]);
    around.close(3);
    around.pass(1_000);
    assert_eq!(in_seat(&around, 2, 2), ["Cleo", "Away"]);

    // Nine beside each other have no room for a word, nor for every figure.
    let mut around = Around::dealt(9, two_hands(), &[]);
    around.open(10);
    around.size(10, SMALL);
    around.press(4, "fold");
    assert_eq!(in_seat(&around, 10, 3), ["Dario", "2k"]);
    assert_eq!(around.seat(10, 3), "Dario, 2,000 chips, folded");
}
