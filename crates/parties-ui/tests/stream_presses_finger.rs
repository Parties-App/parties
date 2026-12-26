//! Headless tests of which presses of a finger and a pen on the buttons that
//! change what is watched count (`stream_presses` has those of the mouse and
//! the keyboard).

mod common;

use std::time::Instant;

use common::{Harness, presses::*, strip};
use parties_ui::{Command, view_model::watched::STAYS_OPEN};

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
}
