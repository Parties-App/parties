//! Headless tests of which presses of a finger and a pen on the buttons that
//! change what is watched count (`stream_presses` has those of the mouse and
//! the keyboard).

mod common;

use std::time::Instant;

use common::{Harness, on_cell, presses::*, strip};
use lurq::app::events::TouchPhase;
use parties_ui::{Command, ShellModel, model::StreamName, view_model::watched::STAYS_OPEN};

/// Nothing is seen of the buttons of a tile at rest: the first tap brings
/// them, and the next one presses.
#[test]
fn a_finger_opens_a_tile_before_it_presses_a_button() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[0, 2], size);
        for (what, index, expected) in [
            ("button", 1, vec![1]),
            ("add", 1, vec![0, 2, 1]),
            ("button", 2, vec![0]),
        ] {
            anew(&mut shell, streams, &[0, 2]);
            let named = shared(&shell);
            let id = tile(named[index]);
            // Where the button is once it is there.
            let at = point_at(&mut shell, &format!("{id}-{what}"));
            shell.tree.mouse_leave_window();
            at_rest(&mut shell);
            assert_eq!(said_at(&mut shell, at), None);
            tap(&mut shell, at);
            assert_eq!(watched(&shell), [named[0], named[2]], "{place}: {id}");
            assert!(
                said_at(&mut shell, at).is_some(),
                "{place}: {id} is not open"
            );
            tap(&mut shell, at);
            let expected: Vec<_> = expected.iter().map(|index| named[*index]).collect();
            assert_eq!(watched(&shell), expected, "{place}: {id}");
            assert_eq!(said_at(&mut shell, at), None, "{place}: {id} is still open");
            // A finger lands nearby, not in the same spot, and is as quick.
            for by in [0.0, 8.0, -8.0] {
                tap(&mut shell, (at.0 + by, at.1 + by));
                assert_eq!(watched(&shell), expected, "{place}: {id}");
            }
            strip::later(&mut shell);
            tap(&mut shell, at);
            assert_eq!(watched(&shell), expected, "{place}: {id}");
            assert!(said_at(&mut shell, at).is_some(), "{place}: {id}");
        }
    }
}

#[test]
fn a_double_tap_across_the_strip_and_the_room_is_one() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        for index in 0..streams {
            anew(&mut shell, streams, &[]);
            let stream = shared(&shell)[index];
            let at = strip::point(&mut shell, &room_tile(stream), MIDDLE);
            for _ in 0..3 {
                tap(&mut shell, at);
                assert_eq!(watched(&shell), [stream], "{place}");
                assert_eq!(shell.model.canvas(), [stream], "{place}");
            }
        }
        anew(&mut shell, streams, &[0]);
        let named = shared(&shell);
        let at = strip::point(&mut shell, &button(named[0]), MIDDLE);
        tap(&mut shell, at);
        for _ in 0..3 {
            tap(&mut shell, at);
            assert_eq!(watched(&shell), [], "{place}");
        }
    }
}

#[test]
fn an_open_tile_closes_by_a_tap_elsewhere_and_after_a_while() {
    let mut shell = window(5, &[0], SIZES[0]);
    let named = shared(&shell);
    let at = strip::point(&mut shell, &button(named[1]), MIDDLE);
    let beside = strip::point(&mut shell, &tile(named[1]), (0.5, 0.95));
    let other = strip::point(&mut shell, &tile(named[2]), (0.5, 0.95));
    let canvas = strip::point(&mut shell, "stream-canvas", MIDDLE);
    let is_open = |shell: &mut Harness| said_at(shell, at).is_some();
    // A tap on the tile keeps it open, one on another opens that.
    tap(&mut shell, beside);
    tap(&mut shell, beside);
    assert!(is_open(&mut shell));
    tap(&mut shell, other);
    assert!(!is_open(&mut shell));
    assert_eq!(strip::words(&mut shell, &tile(named[2])), ["Watch", "Add"]);
    tap(&mut shell, beside);
    assert!(is_open(&mut shell));
    tap(&mut shell, canvas);
    assert!(!is_open(&mut shell));
    tap(&mut shell, beside);
    let opened = Instant::now();
    shell.tree.tick_timers_at(opened + STAYS_OPEN / 2);
    at_rest(&mut shell);
    assert!(is_open(&mut shell));
    shell.tree.tick_timers_at(opened + STAYS_OPEN);
    at_rest(&mut shell);
    assert!(!is_open(&mut shell));
    tap(&mut shell, beside);
    assert!(is_open(&mut shell));
    fills_the_screen(&mut shell, named[0]);
    assert!(!is_open(&mut shell));
    // It closes when it is elsewhere by itself.
    tap(&mut shell, beside);
    end(&mut shell, named[0]);
    assert!(strip::tiles(&mut shell).is_empty());
    let mut shell = window(5, &[1], SIZES[0]);
    let beside = strip::point(&mut shell, &tile(named[2]), (0.5, 0.95));
    tap(&mut shell, beside);
    end(&mut shell, named[0]);
    assert!(strip::words(&mut shell, &tile(named[2])).is_empty());
    assert_eq!(watched(&shell), [named[1]]);
}

/// A finger that stays on the glass for as long as it takes to draw.
fn tap_slowly(shell: &mut Harness, at: At) {
    for phase in [TouchPhase::Start, TouchPhase::End] {
        shell.tree.finger(1, phase, at.0, at.1, None);
        at_rest(shell);
    }
}

/// The bar of a stream is away as the buttons of a tile are: the tap that
/// brings it presses nothing in it, and the next one does what it says.
#[test]
fn a_finger_brings_the_bar_of_a_stream_before_it_presses_a_button() {
    let mut pressed = 0;
    for (streams, size, place) in windows().filter(|(streams, ..)| [3, 6].contains(streams)) {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        for what in BAR {
            let place = format!("{place}: {what}");
            anew(&mut shell, streams, &[0, 1]);
            let picture = strip::point(&mut shell, &on_cell("stream-view", named[0]), MIDDLE);
            shell.move_to(picture);
            settle(&mut shell);
            let id = on_cell(what, named[0]);
            if !shell.exists(&id) {
                continue;
            }
            // Where the button is once it is there.
            let at = strip::point(&mut shell, &id, MIDDLE);
            shell.tree.mouse_leave_window();
            settle(&mut shell);
            assert_eq!(said_at(&mut shell, at), None, "{place}");
            let before = shell.model.snapshot().watching;
            tap_slowly(&mut shell, at);
            assert_eq!(shell.model.snapshot().watching, before, "{place}");
            let says = said_at(&mut shell, at);
            let model = ShellModel::new(shell.model.snapshot());
            model.dispatch(says.unwrap_or_else(|| panic!("{place}: no bar")).command());
            tap(&mut shell, at);
            let after = shell.model.snapshot().watching;
            assert_eq!(after, model.snapshot().watching, "{place}");
            assert_ne!(after, before, "{place}");
            pressed += 1;
        }
    }
    assert!(pressed > 10, "{pressed} were pressed");
}

/// The window goes to the whole screen and comes back.
fn fills_the_screen(shell: &mut Harness, stream: StreamName) {
    for command in [Some(stream.into()), None].map(Command::SetFullscreen) {
        shell.model.dispatch(command);
        settle(shell);
    }
}

/// It goes by itself, by a tap elsewhere, when the picture moves, and when the
/// whole screen was between.
#[test]
fn a_bar_that_a_tap_brought_goes_again() {
    let mut shell = window(5, &[], SIZES[0]);
    let named = shared(&shell);
    let is_open = |shell: &mut Harness| shell.exists(&on_cell("stream-bar", named[0]));
    let ways: [fn(&mut Harness, StreamName); 4] = [
        |shell, _| {
            shell.tree.tick_timers_at(Instant::now() + STAYS_OPEN);
            at_rest(shell);
        },
        |shell, _| {
            let beside = strip::point(shell, "stream-strip", (0.5, 0.95));
            tap(shell, beside);
        },
        |shell, other| end(shell, other),
        fills_the_screen,
    ];
    for (index, goes) in ways.into_iter().enumerate() {
        anew(&mut shell, 5, &[0, 1]);
        let at = strip::point(&mut shell, &on_cell("stream-view", named[0]), (0.5, 0.6));
        tap(&mut shell, at);
        assert!(is_open(&mut shell), "way {index}");
        goes(&mut shell, named[1]);
        assert!(!is_open(&mut shell), "way {index}");
    }
}

/// The tap that sends a stream away lifts off a picture that still fades: it
/// opens nothing there, or the bar would be open without anybody at it once the
/// stream is back.
#[test]
fn a_stream_that_a_tap_sent_away_comes_back_with_its_bar_away() {
    let ways = [
        (
            "stream-back",
            Command::AddStream as fn(StreamName) -> Command,
        ),
        ("stream-pop-out", Command::ReturnStream),
    ];
    // Back while the picture still fades, and long after.
    for ((what, back), later) in ways.into_iter().flat_map(|way| [(way, 20), (way, 1000)]) {
        for others in [vec![0, 1], vec![0, 1, 2, 3]] {
            let mut shell = window_moving(5, &others, SIZES[0], true);
            let stream = shared(&shell)[0];
            let picture = strip::point(&mut shell, &on_cell("stream-view", stream), MIDDLE);
            tap(&mut shell, picture);
            settle(&mut shell);
            let at = strip::point(&mut shell, &on_cell(what, stream), MIDDLE);
            tap(&mut shell, at);
            assert!(!shell.model.canvas().contains(&stream), "{what}");
            shell.advance(later);
            shell.model.dispatch(back(stream));
            at_rest(&mut shell);
            settle(&mut shell);
            assert!(shell.model.canvas().contains(&stream), "{what}");
            let bar = on_cell("stream-bar", stream);
            assert!(!shell.exists(&bar), "{what}: the bar is open");
        }
    }
}

/// With nothing on the canvas there is nothing to put away.
#[test]
fn with_nothing_on_the_canvas_the_first_tap_watches() {
    let mut shell = window(4, &[0], SIZES[0]);
    let named = shared(&shell);
    shell.model.dispatch(Command::PopOutStream(named[0]));
    at_rest(&mut shell);
    let at = strip::point(&mut shell, &tile(named[1]), (0.2, 0.2));
    tap(&mut shell, at);
    assert_eq!(shell.model.canvas(), [named[1]]);
    tap(&mut shell, at);
    assert_eq!(shell.model.canvas(), [named[1]]);
}

/// A pen over the screen shows the buttons as a mouse does.
#[test]
fn a_pen_that_hovers_has_the_buttons() {
    let mut shell = window(4, &[0], SIZES[0]);
    let named = shared(&shell);
    let at = strip::point(&mut shell, &button(named[1]), MIDDLE);
    shell.tree.pen_hover(at.0 + 3.0, at.1);
    shell.tree.pen_hover(at.0, at.1);
    at_rest(&mut shell);
    assert_eq!(said_at(&mut shell, at), Some(Does::Watch(named[1])));
    shell.tree.pen_hover_ended();
    at_rest(&mut shell);
    assert_eq!(said_at(&mut shell, at), None);

    // One that comes to tap says so with a single report.
    let bar = on_cell("stream-bar", named[0]);
    let at = strip::point(&mut shell, &on_cell("stream-view", named[0]), MIDDLE);
    for (x, there) in [(at.0, false), (at.0 + 3.0, true)] {
        shell.tree.pen_hover(x, at.1);
        at_rest(&mut shell);
        assert_eq!(shell.exists(&bar), there, "at {x}");
    }
}
