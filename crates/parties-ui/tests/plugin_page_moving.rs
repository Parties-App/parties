//! Clocks and bars of a page go on by themselves, by the time of the party.

mod common;

use common::page::PageHarness;
use lurq::layout::quad::QuadContent;
use parties_plugin_api::page::{Element, Progress, ProgressValue, Shape, TextRole, Timed};
use parties_ui::{
    fixtures::plugin_pages::{PARTY_MS, Thing, plain},
    theme::{LightId, Tokens},
};

fn clock(target_ms: u64, up: bool) -> Thing {
    Thing::clock("it", TextRole::Number, target_ms, up)
}

fn alone(thing: Thing) -> PageHarness {
    PageHarness::new(Thing::stack("root").wide(300.0).holding([thing]))
}

fn bar(value: ProgressValue) -> Thing {
    let progress = Progress {
        label: plain("Time to act"),
        shape: Shape::Bar,
        value,
    };
    Thing::progress("it", progress)
}

fn timed(paused_at_ms: Option<u64>) -> Timed {
    Timed {
        start_ms: PARTY_MS,
        end_ms: PARTY_MS + 10_000,
        paused_at_ms,
    }
}

/// How much of the bar is full, in pixels.
fn filled(harness: &mut PageHarness) -> f32 {
    let accent = Tokens::for_light(LightId::default()).accent;
    let quads = harness.quads();
    let full = quads
        .iter()
        .find(|quad| matches!(quad.content, QuadContent::Rect { color, .. } if color == accent));
    full.map_or(0.0, |quad| quad.width)
}

#[test]
fn a_clock_counts_down_to_nothing_and_stops_there() {
    let mut harness = alone(clock(PARTY_MS + 3_500, false));
    assert_eq!(harness.text("it"), "0:04");
    let mut shown = Vec::new();
    for _ in 0..5 {
        harness.advance(1_000);
        shown.push(harness.text("it"));
    }
    assert_eq!(shown, ["0:03", "0:02", "0:01", "0:00", "0:00"]);
    // Nothing is waited for any more.
    let drawn = harness.drawn(|harness| {
        for _ in 0..100 {
            harness.advance(1_000);
        }
    });
    assert_eq!(drawn, 0);
}

#[test]
fn a_clock_counts_up_and_has_hours() {
    let mut harness = alone(clock(PARTY_MS - 3_598_200, true));
    assert_eq!(harness.text("it"), "59:58");
    harness.advance(900);
    assert_eq!(harness.text("it"), "59:59");
    harness.advance(1_000);
    assert_eq!(harness.text("it"), "1:00:00");
    // One that has not begun.
    let mut harness = alone(clock(PARTY_MS + 2_000, true));
    assert_eq!(harness.text("it"), "0:00");
    harness.advance(3_000);
    assert_eq!(harness.text("it"), "0:01");
}

#[test]
fn a_clock_is_drawn_once_a_second_and_a_bar_once_a_pixel() {
    let frames = |harness: &mut PageHarness| {
        harness.drawn(|harness| {
            for _ in 0..500 {
                harness.advance(10);
            }
        })
    };
    let mut harness = alone(clock(PARTY_MS + 60_000, false));
    let drawn = frames(&mut harness);
    assert!((5..=6).contains(&drawn), "a clock: {drawn} in 5 s");
    // 300 pixels in 10 s: 150 in half of that.
    let mut harness = alone(bar(ProgressValue::Timed(timed(None))));
    let drawn = frames(&mut harness);
    assert!((120..=160).contains(&drawn), "a bar: {drawn} in 5 s");
    let half = filled(&mut harness);
    assert!((148.0..=151.0).contains(&half), "{half}");
}

#[test]
fn a_bar_is_drawn_no_more_than_thirty_times_a_second() {
    let short = Timed {
        end_ms: PARTY_MS + 1_000,
        ..timed(None)
    };
    let mut harness = alone(bar(ProgressValue::Timed(short)));
    let drawn = harness.drawn(|harness| {
        for _ in 0..1_000 {
            harness.advance(1);
        }
    });
    assert!((25..=31).contains(&drawn), "{drawn} in a second");
}

#[test]
fn a_bar_fills_or_empties_and_stays_at_its_end() {
    let mut fills = alone(bar(ProgressValue::Timed(timed(None))));
    let mut empties = alone(bar(ProgressValue::Left(timed(None))));
    assert_eq!((filled(&mut fills), filled(&mut empties)), (0.0, 300.0));
    for harness in [&mut fills, &mut empties] {
        for _ in 0..400 {
            harness.advance(50);
        }
    }
    assert_eq!((filled(&mut fills), filled(&mut empties)), (300.0, 0.0));
    // One that ends when it begins is over, and nobody divides by nothing.
    let nothing = Timed {
        end_ms: PARTY_MS,
        ..timed(None)
    };
    assert_eq!(
        filled(&mut alone(bar(ProgressValue::Timed(nothing)))),
        300.0
    );
    assert_eq!(filled(&mut alone(bar(ProgressValue::Left(nothing)))), 0.0);
}

#[test]
fn what_is_paused_stands_still_and_goes_on() {
    let mut harness = alone(bar(ProgressValue::Timed(timed(Some(PARTY_MS + 5_000)))));
    assert_eq!(filled(&mut harness), 150.0);
    let drawn = harness.drawn(|harness| {
        for _ in 0..100 {
            harness.advance(100);
        }
    });
    assert_eq!((drawn, filled(&mut harness)), (0, 150.0));
    // It goes on with a page that has another time in it.
    let start = PARTY_MS + 10_000 - 5_000;
    let goes_on = Timed {
        start_ms: start,
        end_ms: start + 10_000,
        paused_at_ms: None,
    };
    harness.show(
        Thing::stack("root")
            .wide(300.0)
            .holding([bar(ProgressValue::Timed(goes_on))]),
    );
    assert_eq!(filled(&mut harness), 150.0);
    for _ in 0..50 {
        harness.advance(50);
    }
    assert!((224.0..=226.0).contains(&filled(&mut harness)));
}

#[test]
fn nothing_runs_while_nobody_sees_the_page_and_all_is_right_after() {
    let mut harness = alone(clock(PARTY_MS + 60_000, false));
    harness.board.set_seen(false);
    harness.pass();
    let drawn = harness.drawn(|harness| {
        for _ in 0..10 {
            harness.advance(1_000);
        }
    });
    assert_eq!((drawn, harness.text("it")), (0, "1:00".to_owned()));
    harness.board.set_seen(true);
    harness.pass();
    assert_eq!(harness.text("it"), "0:50");
    harness.advance(1_000);
    assert_eq!(harness.text("it"), "0:49");
}

#[test]
fn the_time_is_that_of_the_party() {
    let mut harness = alone(clock(PARTY_MS + 60_000, false));
    // Only the window goes on: the party says it is as late as before.
    harness.advance_window(5_000);
    assert_eq!(harness.text("it"), "1:00");
    // A time that is not known shows nothing, and is asked for again.
    harness.set_time(0);
    harness.show(Thing::stack("root").holding([clock(PARTY_MS + 10_000, false)]));
    assert_eq!(harness.text("it"), "");
    harness.set_time(PARTY_MS);
    harness.advance_window(1_000);
    assert_eq!(harness.text("it"), "0:10");
}

#[test]
fn what_becomes_something_else_runs_no_more() {
    let mut harness = alone(clock(PARTY_MS + 60_000, false));
    harness.show(Thing::stack("root").holding([Thing::new("it", Element::Divider)]));
    let drawn = harness.drawn(|harness| {
        for _ in 0..10 {
            harness.advance(1_000);
        }
    });
    assert_eq!(drawn, 0);
}

#[test]
fn when_the_time_of_the_party_goes_back_clocks_and_bars_do() {
    let times = |start_ms, end_ms| Timed {
        start_ms,
        end_ms,
        paused_at_ms: None,
    };
    let page = Thing::column("root").holding([
        Thing::clock("up", TextRole::Number, PARTY_MS, true),
        // It is over before the time goes back.
        Thing::clock("down", TextRole::Number, PARTY_MS + 5_000, false),
        bar(ProgressValue::Timed(times(PARTY_MS, PARTY_MS + 5_000))).wide(100.0),
    ]);
    let mut harness = PageHarness::new(page);
    for _ in 0..10 {
        harness.advance(1_000);
    }
    let both = |harness: &mut PageHarness| (harness.text("up"), harness.text("down"));
    let said = |up: &str, down: &str| (up.to_owned(), down.to_owned());
    assert_eq!(both(&mut harness), said("0:10", "0:00"));
    assert_eq!(filled(&mut harness), 100.0);
    harness.set_time(PARTY_MS + 1_000);
    // It is seen with the next second of the one that goes on.
    harness.advance(1_000);
    assert_eq!(both(&mut harness), said("0:02", "0:03"));
    assert_eq!(filled(&mut harness), 40.0);
}
