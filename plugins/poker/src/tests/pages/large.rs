//! The largest amounts there can be: a stack of 1,000,000, and all of it in the
//! middle. An amount that is cut reads as another one.

use parties_plugin::client::Any;
use parties_plugin::client::build::Length;
use parties_plugin::testing::TestPage;

use super::english::say;
use super::room::{Around, BESIDE, SIZES, SMALL, UPRIGHT, WIDE, below, sized};
use crate::page::Page;
use crate::tests::support::{deck, number};

/// The narrowest page with the wide table, and the phone.
const NARROW: (f32, f32) = (640.0, 520.0);
const PHONE: (f32, f32) = (390.0, 639.0);
/// As large as the scene is on the narrowest page under a finger: 372 of 576 are
/// left of its height.
const NARROW_TOUCH: f32 = 0.645;

/// How wide words of a button are in the bold text of 13 of the client, measured
/// in its font. The figures and commas are counted alone.
const MEASURED: [(&str, f32); 10] = [
    ("Raise to ", 53.0),
    ("Call ", 27.0),
    ("Buy in for ", 63.6),
    ("Leave the table", 96.0),
    ("Leave", 38.0),
    ("Least", 34.0),
    ("All in", 34.0),
    ("Half the pot", 77.0),
    ("Half", 27.0),
    ("Fold", 27.0),
];
const FIGURE: f32 = 8.6;
const COMMA: f32 = 4.1;
/// At each side of the words of a button.
const BESIDE_WORDS: f32 = 14.0;

fn wide(words: &str) -> Option<f32> {
    let begins = |(known, _): &&(&str, f32)| words.starts_with(known);
    let (known, wide) = MEASURED.iter().find(begins)?;
    let figures = words[known.len()..].chars();
    Some(
        wide + figures
            .map(|one| if one == ',' { COMMA } else { FIGURE })
            .sum::<f32>(),
    )
}

fn pixels(length: Length) -> Option<f32> {
    match length {
        Length::Pixels(pixels) => Some(pixels),
        _ => None,
    }
}

/// Every button of the bar with its words and how wide it is there: what has a
/// length is so wide, and the others of a row share what is left.
struct Laid<'a> {
    page: &'a TestPage<Page>,
    buttons: Vec<(String, f32)>,
}

impl Laid<'_> {
    fn bar(page: &TestPage<Page>, size: (f32, f32)) -> Vec<(String, f32)> {
        let buttons = Vec::new();
        let mut laid = Laid { page, buttons };
        let beside = if size == BESIDE { 224.0 + 12.0 } else { 0.0 };
        laid.node(below(page, "bar")[0], size.0 - 2.0 * 12.0 - beside);
        laid.buttons
    }

    fn node(&mut self, at: usize, room: f32) {
        let node = &self.page.nodes()[at];
        if let Any::Button(button) = &node.element {
            // What is as large as its words has room for them.
            let is_as_large = matches!(node.style.width, Length::Content);
            let room = if is_as_large { f32::INFINITY } else { room };
            self.buttons.push((say(&button.label), room));
        }
        let style = &node.style;
        let room = room - style.padding.1 - style.padding.3;
        let all: Vec<usize> = node.children.iter().map(|at| *at as usize).collect();
        let widths: Vec<_> = all.iter().map(|at| self.width(*at)).collect();
        let each = if matches!(node.element, Any::Row) {
            let gaps = style.gap * (all.len() as f32 - 1.0);
            let shares = widths.iter().filter(|width| width.is_none()).count();
            let left = room - gaps - widths.iter().flatten().sum::<f32>();
            left / shares.max(1) as f32
        } else {
            room
        };
        for (at, width) in all.into_iter().zip(widths) {
            self.node(at, width.unwrap_or(each));
        }
    }

    /// None for a share.
    fn width(&self, at: usize) -> Option<f32> {
        let node = &self.page.nodes()[at];
        match (node.style.width, &node.element) {
            (Length::Pixels(pixels), _) => Some(pixels),
            (Length::Share(_), _) => None,
            (Length::Content, Any::Button(button)) => {
                Some(wide(&say(&button.label)).unwrap_or(0.0) + 2.0 * BESIDE_WORDS)
            }
            // "Raise to" before the amounts, and the clocks.
            (Length::Content, _) => Some(56.0),
        }
    }
}

fn has(page: &TestPage<Page>, key: &str) -> bool {
    page.nodes().iter().any(|node| node.key == key)
}

/// The bar of this member in all sizes, for a mouse and for fingers, whose words
/// are larger. Each button has room for its words. `opens` is pressed first where
/// the upright bar is closed.
fn no_button_is_cut(around: &mut Around, member: u64, opens: bool, says: &[&str]) {
    let between = (784.0, 560.0);
    for size in SIZES.into_iter().chain([NARROW, PHONE, between]) {
        for is_touch in [false, true] {
            around.at(member, |page| {
                page.change(|context| {
                    sized(context, size);
                    context.touch = is_touch;
                });
            });
            if opens && has(around.page(member), "open raise") {
                around.press(member, "open raise");
            }
            let all = Laid::bar(around.page(member), size);
            for says in says {
                let has = all.iter().any(|(words, _)| words == says);
                assert!(has, "{says} at {size:?}: {all:?}");
            }
            let larger = if is_touch { 16.0 / 13.0 } else { 1.0 };
            for (words, room) in &all {
                let Some(wide) = wide(words) else {
                    continue;
                };
                let needs = wide * larger + 2.0 * BESIDE_WORDS;
                assert!(
                    needs <= *room,
                    "{words} in {room} at {size:?}, {is_touch}: {all:?}"
                );
            }
        }
    }
}

#[test]
fn a_million_is_not_cut_on_a_button() {
    let cards = deck(&["5c 6d", "Qh 9c", "Ah 3c"], "Qd 9s 4h 2c As");
    let mut around = Around::dealt(3, cards, &million());
    around.press(1, "amount all");
    no_button_is_cut(&mut around, 1, true, &["Raise to 1,000,000"]);
    // A raise of a half leaves the next one a call and a raise of six figures.
    around.size(1, WIDE);
    around.at(1, |page| page.slide("slider", 490_000.0));
    around.presses(&[(1, "raise")]);
    no_button_is_cut(&mut around, 2, false, &["Call 485,000"]);
    around.size(2, WIDE);
    around.press(2, "amount all");
    no_button_is_cut(&mut around, 2, true, &["Raise to 1,000,000"]);
    around.size(2, WIDE);
    around.presses(&[(2, "raise"), (3, "fold")]);
    no_button_is_cut(&mut around, 1, false, &["Call 510,000"]);
    around.size(1, WIDE);
    around.press(1, "call");
    around.comes_to_rest(1);
    let lost = around
        .told(1)
        .seats
        .iter()
        .find(|one| one.chips == 0)
        .cloned();
    let lost = lost.expect("one of two").member;
    no_button_is_cut(&mut around, lost, false, &["Buy in for 1,000,000"]);
    // Where the words are short the button is still called what it does.
    around.size(lost, SMALL);
    let things = super::english::things(around.page(lost)).into_iter();
    let leaves = things.filter(|thing| thing.key == "leave");
    let leaves: Vec<_> = leaves.map(|thing| (thing.words, thing.read)).collect();
    let [(Some(words), Some(read))] = &leaves[..] else {
        panic!("{leaves:?}")
    };
    assert_eq!(
        (words.as_str(), read.as_str()),
        ("Leave", "Leave the table")
    );
}

/// With small amounts there is room for all words.
#[test]
fn the_words_around_an_amount_are_cut_last() {
    let mut around = Around::dealt(2, deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As"), &[]);
    no_button_is_cut(&mut around, 1, true, &["Raise to 40"]);
    for (size, half) in [
        (WIDE, "Half the pot"),
        (BESIDE, "Half the pot"),
        (NARROW, "Half"),
    ] {
        around.size(1, size);
        around.at(1, |page| page.change(|context| context.touch = false));
        assert_eq!(around.words(1, "amount half").as_deref(), Some(half));
    }
}

/// More than any stack at the start, for somebody who won for a whole evening.
#[test]
fn what_is_won_in_a_long_evening_is_not_cut_at_a_seat() {
    let cards = deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As");
    let mut state = Around::dealt(2, cards, &[]).told(1);
    state.hand = None;
    state.seats[1].chips = 12_345_678;
    let mut page: TestPage<Page> = TestPage::new(9);
    page.hear(&state);
    for (size, words) in [
        (BESIDE, "12,345,678"),
        (WIDE, "12,345,678"),
        (PHONE, "12.3m"),
        (SMALL, "12.3m"),
    ] {
        page.change(|context| sized(context, size));
        let texts = below(&page, "seat 1").into_iter();
        let texts = texts.filter_map(|at| match &page.nodes()[at].element {
            Any::Text(label) => Some(say(&label.text)),
            _ => None,
        });
        assert_eq!(texts.collect::<Vec<_>>(), ["Ben", words], "{size:?}");
    }
}

fn million() -> [(&'static str, parties_plugin::server::Value); 1] {
    [("stack", number(1_000_000))]
}

/// How wide the smallest text of a page is: 11, in a scene that is as small as
/// this page makes it.
fn in_scene(words: &str) -> f32 {
    words
        .chars()
        .map(|one| if one == ',' { 3.1 } else { 7.1 })
        .sum()
}

/// Who is away and who is out have a time beside that word.
#[test]
fn how_long_a_seat_is_kept_is_not_cut_on_a_plate() {
    let cards = deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c As");
    let mut state = Around::dealt(2, cards, &[]).told(1);
    state.hand = None;
    for paused_at_ms in [None, Some(0)] {
        let kept = parties_plugin::text::Timed {
            start_ms: 0,
            end_ms: 300_000,
            paused_at_ms,
        };
        let has_page = true;
        state.seats[0].away = Some(crate::talk::Away { kept, has_page });
        (state.seats[1].chips, state.seats[1].out) = (0, Some(kept));
        let mut page: TestPage<Page> = TestPage::new(9);
        page.hear(&state);
        for size in [WIDE, NARROW] {
            page.change(|context| sized(context, size));
            for (seat, word) in [("seat 0", "Away"), ("seat 1", "Out")] {
                let nodes = page.nodes();
                let all: Vec<_> = below(&page, seat)
                    .into_iter()
                    .map(|at| &nodes[at])
                    .collect();
                let has = all.iter().any(
                    |node| matches!(&node.element, Any::Text(label) if say(&label.text) == word),
                );
                assert!(has, "{word}");
                let is_time = |element: &Any| match element {
                    Any::Clock(_) => true,
                    Any::Text(label) => say(&label.text) == "5:00",
                    _ => false,
                };
                assert!(all.iter().any(|node| is_time(&node.element)), "{word}");
                let needs = in_scene(word) + 4.0 + in_scene("5:00");
                assert!(needs <= (116.0 - 12.0) * NARROW_TOUCH, "{word}");
            }
        }
        // That of who is out is called as ever.
        assert_eq!(super::room::name(&page, "seat 1"), "Ben, 0 chips");
    }
}

/// On a plate and below a picture all of it is there, or so many millions.
#[test]
fn a_million_is_not_cut_at_a_seat() {
    for players in [2, 6, 7, 9] {
        let cards = deck(&["Qs Qc", "Qh 9c"], "Qd 9s 4h 2c 3s");
        let mut around = Around::dealt(players, cards, &million());
        around.open(20);
        let looks = |around: &mut Around, seen: &mut Vec<String>| {
            for (size, is_touch, scale) in [
                (BESIDE, false, 0.94),
                (NARROW, false, 0.67),
                // The bar is higher, and the table has less.
                (NARROW, true, NARROW_TOUCH),
                (UPRIGHT, false, 0.9),
                (PHONE, true, 0.806),
                (SMALL, true, 0.81),
            ] {
                around.size(20, size);
                around.at(20, |page| page.change(|context| context.touch = is_touch));
                let page = around.page(20);
                for seat in 0..players {
                    for at in below(page, &format!("seat {seat}")) {
                        let node = &page.nodes()[at];
                        let Any::Text(label) = &node.element else {
                            continue;
                        };
                        let words = say(&label.text);
                        let sign = words.trim_start_matches('+');
                        // A time is no amount.
                        if words.contains(':')
                            || !sign.starts_with(|one: char| one.is_ascii_digit())
                        {
                            continue;
                        }
                        let room = pixels(node.style.width).expect("a width") * scale;
                        let needs = in_scene(&words);
                        assert!(needs <= room, "{words} in {room} of {players} at {size:?}");
                        seen.push(words);
                    }
                }
            }
        };
        let mut seen = Vec::new();
        looks(&mut around, &mut seen);
        let first = if players == 2 { 1 } else { 4.min(players) };
        for member in (1..=players)
            .cycle()
            .skip(first as usize - 1)
            .take(players as usize)
        {
            let key = match member {
                one if one == first => "raise",
                one if (one % players) + 1 == first || players == 2 => "call",
                _ => "fold",
            };
            if key == "raise" {
                around.press(member, "amount all");
            }
            around.press(member, key);
            around.pass(300);
        }
        around.comes_to_rest(20);
        looks(&mut around, &mut seen);
        let has = |words: &str| seen.iter().any(|one| one == words);
        assert!(has("990,000") || has("990k"), "{seen:?}");
        let has_won = |one: &String| one.starts_with('+') && one.ends_with('m');
        assert!(seen.iter().any(has_won), "{seen:?}");
        // Six beside each other have not even the room for these figures.
        assert_eq!(has("990k"), players > 2, "{seen:?}");
    }
}
