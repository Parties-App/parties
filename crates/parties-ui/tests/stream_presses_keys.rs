//! Headless tests of the keyboard on the buttons that change what is watched: a
//! key is one press until it is let go, whatever has the keyboard by then, and
//! the keyboard goes on somewhere when what it was on goes
//! (`stream_presses` has the presses of the mouse).

mod common;

use common::{Harness, on_cell, presses::*, strip};
use parties_ui::{Command, fixtures, model::StreamName};

/// Holds `key` on `id`, and lets it go. The system's first repeat comes when
/// it likes.
fn hold(shell: &mut Harness, id: &str, key: &str, place: &str) -> Vec<StreamName> {
    let (before, name) = (watched(shell), shell.name(id));
    strip::focus(shell, &name);
    key_down(shell, key);
    let after = watched(shell);
    assert_ne!(after, before, "{place}: {id}");
    for repeat in 0..4 {
        if repeat != 1 {
            strip::later(shell);
        }
        key_down(shell, key);
        assert_eq!(watched(shell), after, "{place}: {id}, repeat {repeat}");
        assert!(shell.focused().is_some(), "{place}: {id}");
    }
    key_up(shell, key);
    after
}

/// Presses the button the keyboard came to: with the key let go it counts.
fn press_on(shell: &mut Harness, key: &str, place: &str) {
    let before = watched(shell);
    let said = said_by_the_keyboard(shell).unwrap_or_else(|| panic!("{place}: no button"));
    shell.key(key);
    at_rest(shell);
    assert_eq!(watched(shell), said.to(&before), "{place}: {said:?}");
    assert!(shell.focused().is_some(), "{place}: {said:?}");
}

#[test]
fn a_key_that_is_held_is_one_press_until_it_is_let_go() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[0], size);
        for key in ["Enter", " "] {
            // "Stop watching" on the last stream: the tiles of the room.
            anew(&mut shell, streams, &[0]);
            let named = shared(&shell);
            assert_eq!(hold(&mut shell, &button(named[0]), key, &place), []);
            assert_eq!(shell.focused(), Some(room_tile(named[0])), "{place}");
            press_on(&mut shell, key, &place);
            assert_eq!(watched(&shell), [named[0]], "{place}");
            assert_eq!(shell.focused(), Some(button(named[0])), "{place}");

            // "Add" and "Watch".
            anew(&mut shell, streams, &[0]);
            hold(&mut shell, &add(named[1]), key, &place);
            assert_eq!(watched(&shell), [named[0], named[1]], "{place}");
            press_on(&mut shell, key, &place);
            hold(&mut shell, &button(named[2]), key, &place);
            assert_eq!(watched(&shell), [named[2]], "{place}");
            press_on(&mut shell, key, &place);

            // A tile of the room.
            let last = room_tile(named[streams - 1]);
            anew(&mut shell, streams, &[]);
            hold(&mut shell, &last, key, &place);
            assert_eq!(watched(&shell), [named[streams - 1]], "{place}");
            press_on(&mut shell, key, &place);
        }
    }
}

/// The bar goes with its stream, and the keyboard goes on where the stream is
/// to be had.
#[test]
fn a_key_that_is_held_on_the_way_back_is_one_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        for on_canvas in [1, 2, 3] {
            let at: Vec<usize> = (0..on_canvas).collect();
            anew(&mut shell, streams, &at);
            let named = shared(&shell);
            shell.over_stream();
            if !shell.exists("stream-back") {
                continue;
            }
            let after = hold(&mut shell, "stream-back", "Enter", &place);
            assert_eq!(after, named[1..on_canvas], "{place}");
            press_on(&mut shell, "Enter", &place);
        }
    }
}

/// The key comes up over another window, or the window hears of none: the
/// tile is not locked for good.
#[test]
fn a_key_whose_release_is_not_heard_does_not_lock_the_tile() {
    let mut shell = window(3, &[0], SIZES[0]);
    let named = shared(&shell);
    strip::focus(&mut shell, &add(named[1]));
    key_down(&mut shell, "Enter");
    shell.model.window_has_keyboard(false);
    shell.model.window_has_keyboard(true);
    key_down(&mut shell, "Enter");
    assert_eq!(watched(&shell), [named[0]]);
    // The mouse has nothing to do with a key that is held.
    let at = point_at(&mut shell, &button(named[2]));
    press_here(&mut shell, at);
    assert_eq!(watched(&shell), [named[2]]);
}

/// With one stream the strip has none to choose from: the keyboard goes to
/// the canvas, and back to what the room has of the stream.
#[test]
fn with_one_stream_the_keyboard_goes_to_the_canvas_and_back() {
    for moving in [false, true] {
        let mut shell = window_moving(1, &[], SIZES[0], moving);
        let named = shared(&shell);
        let watch = format!("{}-watch", room_tile(named[0]));
        assert_eq!(hold(&mut shell, &watch, "Enter", "room"), named);
        assert_eq!(shell.focused().as_deref(), Some("stream-back"));
        assert_eq!(hold(&mut shell, "stream-back", "Enter", "bar"), []);
        let on = shell.focused().unwrap_or_default();
        assert!(on.starts_with(&room_tile(named[0])), "{on}");
    }
}

fn way_back(stream: StreamName) -> String {
    on_cell("stream-back", stream)
}

/// A picture that goes into a window of its own leaves the keyboard to the one
/// that has its place on the canvas now, else to the last, and the last of all
/// to the button that brings it back; that one to the picture that came back.
#[test]
fn a_picture_that_pops_out_and_comes_back_takes_the_keyboard_along() {
    for moving in [false, true] {
        for (streams, size, place) in windows() {
            for on_canvas in 1..=3 {
                let at: Vec<usize> = (0..on_canvas).collect();
                let mut shell = window_moving(streams, &at, size, moving);
                let named = shared(&shell);
                for (popped, &gone) in named.iter().enumerate().take(on_canvas) {
                    let place = format!("{place}, {popped} of {on_canvas}");
                    anew(&mut shell, streams, &at);
                    let id = on_cell("stream-view", gone);
                    let middle = strip::point(&mut shell, &id, MIDDLE);
                    shell.move_to(middle);
                    at_rest(&mut shell);
                    let pop_out = on_cell("stream-pop-out", gone);
                    if !shell.exists(&pop_out) {
                        continue;
                    }
                    strip::focus(&mut shell, &pop_out);
                    key_down(&mut shell, "Enter");
                    assert_eq!(shell.model.popped_out(), [gone], "{place}");
                    let canvas = shell.model.canvas();
                    let next = canvas.get(popped).or(canvas.last());
                    let next = next.map_or("stream-return".to_owned(), |next| {
                        canvas_stop(&shell, *next)
                    });
                    for _ in 0..3 {
                        assert_eq!(keyboard_on(&shell), Some(next.clone()), "{place}");
                        key_down(&mut shell, "Enter");
                        assert_eq!(shell.model.canvas(), canvas, "{place}: the key is held");
                    }
                    key_up(&mut shell, "Enter");
                    if canvas.is_empty() {
                        key_down(&mut shell, "Enter");
                        key_down(&mut shell, "Enter");
                        key_up(&mut shell, "Enter");
                        assert_eq!(shell.model.canvas(), [gone], "{place}");
                        assert_eq!(keyboard_on(&shell), Some(way_back(gone)), "{place}");
                    }
                }
            }
        }
    }
}

/// A stream alone in a window that is too low for a bar has nothing to come to:
/// the keyboard goes on to its tile in the strip.
#[test]
fn a_picture_without_room_for_a_bar_passes_the_keyboard_on() {
    for moving in [false, true] {
        let mut shell = window_moving(5, &[0, 1], (1020, 340), moving);
        let named = shared(&shell);
        let pictures = fixtures::canvas_pictures(&shell.model.snapshot(), &[(320, 100)]);
        shell.model.set_stream_surfaces(pictures);
        settle(&mut shell);
        assert!(tab_to(&mut shell, "stream-pop-out", named[0]));
        shell.key("Enter");
        at_rest(&mut shell);
        assert_eq!(shell.model.canvas(), [named[1]]);
        let picture = strip::point(&mut shell, &on_cell("stream-view", named[1]), MIDDLE);
        shell.move_to(picture);
        settle(&mut shell);
        assert!(!shell.exists(&way_back(named[1])), "it has room for a bar");
        let on = keyboard_on(&shell).unwrap_or_default();
        assert!(on.starts_with(&tile(named[1])), "{on}");
    }
}

/// The pointer rests on the bar of the picture that the keyboard goes to. That
/// bar waits for a move of the pointer, and stays for the keyboard.
#[test]
fn the_keyboard_stays_in_a_bar_that_waits_for_the_pointer() {
    for moving in [false, true] {
        let mut pressed = 0;
        for size in SIZES {
            let mut shell = window_moving(5, &[], size, moving);
            let named = shared(&shell);
            for (popped, what) in [0, 1].into_iter().flat_map(|on| BAR.map(|what| (on, what))) {
                let (gone, stays) = (named[popped], named[1 - popped]);
                anew(&mut shell, 5, &[0, 1]);
                let picture = strip::point(&mut shell, &on_cell("stream-view", stays), MIDDLE);
                shell.move_to(picture);
                settle(&mut shell);
                let (what, pop_out) = (on_cell(what, stays), "stream-pop-out");
                if !shell.exists(&what) || !tab_to(&mut shell, pop_out, gone) {
                    continue;
                }
                point_at(&mut shell, &what);
                shell.key("Enter");
                at_rest(&mut shell);
                assert_eq!(shell.model.popped_out(), [gone], "{size:?}: {what}");
                assert_eq!(
                    keyboard_on(&shell),
                    Some(way_back(stays)),
                    "{size:?}: {what}"
                );
                pressed += 1;
            }
        }
        assert!(pressed > 8, "{pressed} were pressed");
    }
}

/// With one stream in the room there is no strip to go to. The picture that goes
/// may fade still, whether a key pressed its button or a command came.
#[test]
fn the_only_stream_pops_out_and_comes_back_with_the_keyboard() {
    for (moving, by_key) in [(false, true), (false, false), (true, true), (true, false)] {
        let mut shell = window_moving(1, &[0], SIZES[0], moving);
        let stream = shared(&shell)[0];
        assert!(tab_to(&mut shell, "stream-pop-out", stream));
        match by_key {
            true => shell.key("Enter"),
            false => shell.model.dispatch(Command::PopOutStream(stream)),
        };
        settle(&mut shell);
        assert_eq!(keyboard_on(&shell).as_deref(), Some("stream-return"));
        shell.key("Enter");
        settle(&mut shell);
        assert_eq!(shell.model.canvas(), [stream]);
        assert_eq!(keyboard_on(&shell), Some(way_back(stream)));
    }
}

/// The keyboard may come to a button that knows nothing of streams that are
/// watched: that of the diagnostics of the user's own share.
#[test]
fn a_key_that_is_held_presses_nothing_else_in_the_window() {
    for (streams, size, place) in windows() {
        for key in ["Enter", " "] {
            let mut shell = window(streams, &[0], size);
            let own = share_too(&mut shell);
            strip::press(&mut shell, &tile(own), "button");
            assert_eq!(watched(&shell), [own], "{place}");
            shell.over_stream();
            strip::later(&mut shell);
            settle(&mut shell);
            strip::focus(&mut shell, &way_back(own));
            key_down(&mut shell, key);
            assert_eq!(watched(&shell), [], "{place}");
            let button = own_diagnostics(own);
            for _ in 0..3 {
                assert_eq!(keyboard_on(&shell), Some(button.clone()), "{place}");
                key_down(&mut shell, key);
                let open = shell.model.snapshot().diagnostics.share;
                assert!(open.is_none(), "{place}: the key is held");
            }
            key_up(&mut shell, key);
            shell.key(key);
            let open = shell.model.snapshot().diagnostics.share;
            assert!(open.is_some(), "{place}: a press of its own");
        }
    }
}

/// The release of a key may never be heard: it locks no other.
#[test]
fn a_key_that_was_never_let_go_locks_no_other() {
    let mut shell = window(5, &[0], SIZES[0]);
    let named = shared(&shell);
    strip::focus(&mut shell, &add(named[1]));
    key_down(&mut shell, " ");
    assert_eq!(watched(&shell), [named[0], named[1]]);
    for (stream, expected) in [(named[2], 3), (named[3], 4)] {
        strip::focus(&mut shell, &add(stream));
        shell.key("Enter");
        at_rest(&mut shell);
        assert_eq!(watched(&shell), named[..expected]);
    }
    // It is held for all the window knows.
    key_down(&mut shell, " ");
    assert_eq!(watched(&shell), named[..4]);
    key_up(&mut shell, " ");
    shell.key(" ");
    assert_eq!(watched(&shell).len(), 3);
}

/// Streams end by themselves too, and the keyboard was on them.
#[test]
fn the_keyboard_is_somewhere_when_what_it_was_on_ends() {
    for moving in [false, true] {
        for (streams, size, place) in windows() {
            let mut shell = window_moving(streams, &[], size, moving);
            let named = shared(&shell);
            // On the canvas: the picture in its place, else the last one.
            for (ended, next) in [(0, 1), (1, 2), (2, 1)] {
                anew(&mut shell, streams, &[0, 1, 2]);
                if !tab_to(&mut shell, "stream-back", named[ended]) {
                    continue;
                }
                let place = format!("{place}, {ended} ends");
                assert_eq!(keyboard_on(&shell), Some(way_back(named[ended])), "{place}");
                end(&mut shell, named[ended]);
                let on = canvas_stop(&shell, named[next]);
                assert_eq!(keyboard_on(&shell), Some(on), "{place}");
            }
            // The last one of the canvas: the tiles of the room come.
            for from in [way_back(named[0]), button(named[0]), add(named[1])] {
                anew(&mut shell, streams, &[0]);
                assert!(tab_to(&mut shell, "stream-back", named[0]), "{place}");
                if from != way_back(named[0]) {
                    strip::focus(&mut shell, &from);
                }
                settle(&mut shell);
                end(&mut shell, named[0]);
                assert_eq!(
                    keyboard_on(&shell),
                    Some(room_tile(named[1])),
                    "{place}: {from}"
                );
            }
            // A tile of the room: the one in its place, else the last one.
            for (ended, next) in [(0, 1), (streams - 1, streams - 2)] {
                anew(&mut shell, streams, &[]);
                strip::focus(&mut shell, &room_tile(named[ended]));
                end(&mut shell, named[ended]);
                let on = keyboard_on(&shell);
                assert_eq!(on, Some(room_tile(named[next])), "{place}, {ended} ends");
            }
        }
    }
}
