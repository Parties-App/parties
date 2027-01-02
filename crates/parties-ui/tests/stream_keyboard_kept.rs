//! Headless tests of what becomes of the keyboard in the bar of a stream when
//! the bar becomes another by itself: the cell crosses a size, a control goes,
//! or a stream had the whole screen meanwhile. It keeps its button, and where
//! that is not there any more it goes to the picture. It is never nowhere.

mod common;

use common::canvas::{canvas, canvas_in, cell, opened_in, resize, send};
use common::{Harness, on_cell, presses::*, strip::focus};
use parties_ui::Command;
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{CameraInset, Corner, ShellState, StreamName, StreamSource};

const WIDE: (u32, u32) = (1440, 900);
const LEAST: (u32, u32) = (1020, 640);

/// The controls of a stream that has a camera beside it, in their order.
const CONTROLS: [&str; 7] = [
    "stream-back",
    "stream-mute",
    "stream-volume",
    "stream-camera-toggle",
    "stream-diagnostics-toggle",
    "stream-pop-out",
    "stream-fullscreen",
];

/// What has the keyboard when it is on the control `what`.
fn on(what: &str, stream: StreamName) -> Option<String> {
    let id = on_cell(what, stream);
    Some(match what {
        "stream-volume" => format!("{id}-slider"),
        _ => id,
    })
}

fn has(shell: &mut Harness, what: &str, stream: StreamName) -> bool {
    shell
        .tree
        .get_element_by_id(&on_cell(what, stream))
        .is_some()
}

/// Goes on with Tab from the picture of `stream` until the keyboard is on `what`.
fn tab_on(shell: &mut Harness, what: &str, stream: StreamName) {
    if shell.model.canvas().len() > 1 {
        focus(shell, &picture_stop(stream));
        if what == "stream-stop" {
            // The ring shows once a key was used.
            shell.keys("Shift", true);
            return;
        }
    }
    for _ in 0..80 {
        if keyboard_on(shell) == on(what, stream) {
            return;
        }
        shell.key("Tab");
        shell.pass();
    }
    panic!("Tab does not come to {what} of {stream:?}");
}

/// `count` streams, those of a screen with the camera of the one who shares.
fn with_cameras(count: usize) -> ShellState {
    let mut state = fixtures::glass_canvas(&Pictures::none(), count);
    for view in &mut state.watching.streams {
        view.camera = (view.source == StreamSource::Screen).then_some(CameraInset {
            hidden: false,
            corner: Corner::TopRight,
        });
    }
    state
}

fn width(shell: &mut Harness, stream: StreamName) -> f32 {
    cell(shell, stream).2
}

/// The keyboard is on `what` still: what a key does there, it does.
fn answers(shell: &mut Harness, what: &str, stream: StreamName) {
    assert_eq!(keyboard_on(shell), on(what, stream));
    assert!(shell.ringed(), "{what} shows it");
    let muted = shell.model.watched(stream).expect("watched").muted;
    match what {
        "stream-mute" => {
            shell.key("Enter");
            let view = shell.model.watched(stream).expect("watched");
            assert_ne!(view.muted, muted);
        }
        "stream-fullscreen" => {
            shell.key("Enter");
            assert_eq!(shell.model.full_screen(), Some(stream.into()));
        }
        _ => {}
    }
}

/// Across 350 by 160 and back, where the small bar has everything the large
/// one has.
#[test]
fn the_keyboard_keeps_its_control_from_the_large_bar_to_the_small_one_and_back() {
    for moving in [false, true] {
        let controls = CONTROLS.iter().filter(|it| **it != "stream-camera-toggle");
        for what in controls {
            for (from, to) in [(WIDE, LEAST), (LEAST, WIDE)] {
                let mut shell = canvas_in(moving, 2, &MIXED[..1], from);
                let stream = shell.model.canvas()[0];
                tab_on(&mut shell, what, stream);
                resize(&mut shell, to);
                settle(&mut shell);
                let large = to == WIDE;
                assert_eq!(width(&mut shell, stream) >= 350.0, large);
                answers(&mut shell, what, stream);
            }
        }
    }
}

/// The other stream ends by itself, and what was in a small cell has the canvas
/// for itself.
#[test]
fn the_keyboard_keeps_its_control_when_another_stream_ends() {
    for moving in [false, true] {
        let controls = CONTROLS.iter().filter(|it| **it != "stream-camera-toggle");
        for what in controls {
            for (count, stays) in [(2, 0), (2, 1), (3, 0)] {
                let mut shell = canvas_in(moving, count, &MIXED[..1], LEAST);
                let named = shell.model.canvas();
                let is_large = |shell: &mut Harness| width(shell, named[stays]) >= 350.0;
                let mut sizes = vec![is_large(&mut shell)];
                tab_on(&mut shell, what, named[stays]);
                for ends in named.iter().filter(|name| **name != named[stays]) {
                    end(&mut shell, *ends);
                    settle(&mut shell);
                    sizes.push(is_large(&mut shell));
                    assert_eq!(
                        keyboard_on(&shell),
                        on(what, named[stays]),
                        "{what} of {count}"
                    );
                }
                let expected: &[bool] = if count == 2 {
                    &[false, true]
                } else {
                    &[true, false, true]
                };
                assert_eq!(sizes, expected, "the bar was another each time");
                answers(&mut shell, what, named[stays]);
            }
        }
    }
}

/// Across 480 by 210 the button of the camera comes and goes, before others.
#[test]
fn a_camera_that_goes_takes_only_its_own_button_from_the_keyboard() {
    for moving in [false, true] {
        let sizes = [(1920, 1080), WIDE];
        for what in CONTROLS {
            for (from, to) in [(sizes[0], sizes[1]), (sizes[1], sizes[0])] {
                let has_it = from == sizes[0];
                if what == "stream-camera-toggle" && !has_it {
                    continue;
                }
                let mut shell = opened_in(moving, with_cameras(4), &MIXED[..1], from);
                let stream = shell.model.canvas()[1];
                assert_eq!(width(&mut shell, stream) >= 480.0, has_it);
                tab_on(&mut shell, what, stream);
                assert_eq!(has(&mut shell, "stream-camera-toggle", stream), has_it);
                resize(&mut shell, to);
                settle(&mut shell);
                assert!(width(&mut shell, stream) >= 350.0);
                assert_eq!(has(&mut shell, "stream-camera-toggle", stream), !has_it);
                if what == "stream-camera-toggle" {
                    assert_eq!(keyboard_on(&shell), Some(picture_stop(stream)));
                } else {
                    answers(&mut shell, what, stream);
                }
            }
        }
    }
}

/// Under 244 the slider goes, under 176 the diagnostics and under 144 the
/// window of its own.
#[test]
fn from_a_control_that_goes_the_keyboard_goes_to_the_picture() {
    for moving in [false, true] {
        let narrow = (900, 640);
        for (count, least, gone) in [
            (4, LEAST, &["stream-volume"][..]),
            (
                8,
                narrow,
                &[
                    "stream-volume",
                    "stream-diagnostics-toggle",
                    "stream-pop-out",
                ][..],
            ),
        ] {
            for what in CONTROLS {
                if what == "stream-camera-toggle" {
                    continue;
                }
                let mut shell = canvas_in(moving, count, &MIXED[..1], WIDE);
                let stream = shell.model.canvas()[1];
                assert!(width(&mut shell, stream) >= 244.0);
                tab_on(&mut shell, what, stream);
                resize(&mut shell, least);
                settle(&mut shell);
                assert!(width(&mut shell, stream) < 244.0);
                let is_gone = !has(&mut shell, what, stream);
                assert_eq!(is_gone, gone.contains(&what), "{what} of {count}");
                if !gone.contains(&what) {
                    answers(&mut shell, what, stream);
                    continue;
                }
                assert_eq!(keyboard_on(&shell), Some(picture_stop(stream)), "{what}");
                assert!(has(&mut shell, "stream-bar", stream), "its bar is there");
                shell.key("ArrowLeft");
                shell.pass();
                let first = shell.model.canvas()[0];
                assert_eq!(keyboard_on(&shell), Some(picture_stop(first)));
            }
            // And back: a control that comes takes it from none.
            for what in CONTROLS {
                let mut shell = canvas_in(moving, count, &MIXED[..1], least);
                let stream = shell.model.canvas()[1];
                if what == "stream-camera-toggle" || gone.contains(&what) {
                    continue;
                }
                tab_on(&mut shell, what, stream);
                resize(&mut shell, WIDE);
                settle(&mut shell);
                assert!(width(&mut shell, stream) >= 244.0);
                answers(&mut shell, what, stream);
            }
        }
    }
}

/// The one who shares puts the camera off, or stops the sound. A stream that is
/// alone has no stop but its bar.
#[test]
fn from_a_control_the_stream_has_no_more_the_keyboard_goes_to_the_picture() {
    for moving in [false, true] {
        for count in [1, 2] {
            for what in ["stream-camera-toggle", "stream-mute", "stream-volume"] {
                let mut shell = opened_in(moving, with_cameras(count), &MIXED[..1], WIDE);
                let stream = shell.model.canvas()[0];
                tab_on(&mut shell, what, stream);
                let mut state = shell.model.snapshot();
                for view in &mut state.watching.streams {
                    match what {
                        "stream-camera-toggle" => view.camera = None,
                        _ => view.has_sound = false,
                    }
                }
                shell.model.apply(state);
                settle(&mut shell);
                let expected = canvas_stop(&shell, stream);
                assert_eq!(keyboard_on(&shell), Some(expected), "{what} of {count}");
                assert!(has(&mut shell, "stream-bar", stream));
            }
        }
    }
}

fn escape(shell: &mut Harness) {
    shell.key("Escape");
    settle(shell);
    assert_eq!(shell.model.full_screen(), None);
}

/// After the whole screen the keyboard is where it was: on the picture, or on
/// the button that was pressed.
#[test]
fn after_the_whole_screen_the_keyboard_is_where_it_was() {
    for moving in [false, true] {
        for (count, window) in [(3, WIDE), (8, LEAST), (1, WIDE)] {
            let from: &[&str] = if count == 1 {
                &["stream-fullscreen"]
            } else {
                &["stream-stop", "stream-fullscreen"]
            };
            for what in from {
                let mut shell = canvas_in(moving, count, &MIXED[..1], window);
                let named = shell.model.canvas();
                let stream = *named.last().expect("one");
                tab_on(&mut shell, what, stream);
                shell.key("Enter");
                settle(&mut shell);
                assert_eq!(shell.model.full_screen(), Some(stream.into()));
                // The keys were used there too.
                shell.key("Tab");
                settle(&mut shell);
                escape(&mut shell);
                assert_eq!(
                    keyboard_on(&shell),
                    Some(on_cell(what, stream)),
                    "of {count}"
                );
                assert!(shell.ringed());
                assert!(has(&mut shell, "stream-bar", stream));
                if *what == "stream-stop" {
                    shell.key("Home");
                    shell.pass();
                    assert_eq!(keyboard_on(&shell), Some(picture_stop(named[0])));
                }
            }
        }
    }
}

/// The picture is gone by then: as where a picture goes, the one that has its
/// place has the keyboard, and after the last one the tiles of the room.
#[test]
fn after_the_whole_screen_of_a_stream_that_ended_the_next_has_the_keyboard() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 3, &MIXED[..1], WIDE);
        let named = shell.model.canvas();
        for (goes, next) in [(1, 2), (2, 0)] {
            tab_on(&mut shell, "stream-fullscreen", named[goes]);
            shell.key("Enter");
            settle(&mut shell);
            end(&mut shell, named[goes]);
            settle(&mut shell);
            assert_eq!(shell.model.full_screen(), None);
            let expected = canvas_stop(&shell, named[next]);
            assert_eq!(keyboard_on(&shell), Some(expected));
        }
        tab_on(&mut shell, "stream-fullscreen", named[0]);
        shell.key("Enter");
        settle(&mut shell);
        end(&mut shell, named[0]);
        settle(&mut shell);
        assert!(shell.model.canvas().is_empty());
        let on = keyboard_on(&shell).unwrap_or_default();
        assert!(on.starts_with("stage-"), "{on:?} is no tile of the room");
    }
}

/// Another picture went meanwhile: the keyboard is where it was all the same.
#[test]
fn what_goes_behind_the_whole_screen_takes_the_keyboard_from_nothing() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 3, &MIXED[..1], WIDE);
        let named = shell.model.canvas();
        tab_on(&mut shell, "stream-fullscreen", named[1]);
        shell.key("Enter");
        settle(&mut shell);
        for goes in [named[0], named[2]] {
            end(&mut shell, goes);
            settle(&mut shell);
            assert_eq!(shell.model.full_screen(), Some(named[1].into()));
        }
        escape(&mut shell);
        assert_eq!(keyboard_on(&shell), on("stream-fullscreen", named[1]));
    }
}

/// A press lets the keyboard go, and does not bring it back.
#[test]
fn the_mouse_that_leaves_the_whole_screen_brings_no_keyboard() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 3, &MIXED[..1], WIDE);
        let stream = shell.model.canvas()[1];
        tab_on(&mut shell, "stream-fullscreen", stream);
        shell.key("Enter");
        settle(&mut shell);
        shell.click("stream-fullscreen");
        settle(&mut shell);
        assert_eq!(shell.model.full_screen(), None);
        assert_eq!(keyboard_on(&shell), None);
        assert!(!shell.ringed());
    }
}

/// Tab goes through the bar the keyboard is in, whichever picture it was on
/// before: the canvas is told by the bar.
#[test]
fn tab_goes_on_in_the_bar_the_keyboard_came_to_by_itself() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 2, &MIXED[..1], WIDE);
        let named = shell.model.canvas();
        // The second is alone, and there the keyboard comes into its bar with Tab.
        send(&mut shell, Command::PopOutStream(named[0]));
        settle(&mut shell);
        tab_on(&mut shell, "stream-mute", named[1]);
        let returns = |shell: &mut Harness| {
            let mut state = shell.model.snapshot();
            state.watching.streams[0].popped_out = false;
            shell.model.apply(state);
            settle(shell);
        };
        returns(&mut shell);
        assert_eq!(shell.model.canvas(), named);
        assert_eq!(keyboard_on(&shell), on("stream-mute", named[1]));
        shell.key("Tab");
        settle(&mut shell);
        assert_eq!(keyboard_on(&shell), on("stream-volume", named[1]));
    }
}

/// A press on the slider leaves the keyboard there: Tab goes on from it.
#[test]
fn tab_goes_on_from_the_slider_a_press_was_on() {
    let mut shell = canvas(2, &MIXED[..1], WIDE);
    let stream = shell.model.canvas()[1];
    let (x, y, width, height) = cell(&mut shell, stream);
    shell.move_to((x + width * 0.4, y + height * 0.5));
    settle(&mut shell);
    let slider = on("stream-volume", stream).expect("a name");
    shell.click(&slider);
    settle(&mut shell);
    shell.key("Tab");
    settle(&mut shell);
    assert_eq!(keyboard_on(&shell), on("stream-diagnostics-toggle", stream));
}

/// The canvas empties while a stream is in a window of its own: the other ends or
/// is taken off, with the keyboard in its bar. The picture that goes may fade still.
#[test]
fn from_the_last_picture_the_keyboard_goes_to_the_button_that_brings_streams_back() {
    let takes_off = |shell: &mut Harness, stream| send(shell, Command::LeaveStream(stream));
    for moving in [false, true] {
        for goes in [end, takes_off] {
            for what in ["stream-back", "stream-fullscreen"] {
                let mut shell = canvas_in(moving, 2, &MIXED[..1], WIDE);
                let named = shell.model.canvas();
                send(&mut shell, Command::PopOutStream(named[0]));
                settle(&mut shell);
                tab_on(&mut shell, what, named[1]);
                goes(&mut shell, named[1]);
                settle(&mut shell);
                assert!(shell.model.canvas().is_empty());
                assert_eq!(keyboard_on(&shell).as_deref(), Some(BRING_BACK), "{what}");
                assert!(shell.ringed());
                shell.key("Enter");
                settle(&mut shell);
                let back = shell.model.canvas();
                assert!(back.contains(&named[0]), "it does what it says");
                assert_eq!(keyboard_on(&shell), Some(canvas_stop(&shell, back[0])));
            }
        }
    }
}

/// With one stream left the strip has no tile of a stream any more: from the one
/// that goes the keyboard goes to the canvas, to the bar of the stream there or to
/// the button that brings it back.
#[test]
fn from_the_last_tiles_of_the_strip_the_keyboard_goes_to_the_canvas() {
    for moving in [false, true] {
        for (goes, stays) in [(0, 1), (1, 0)] {
            for apart in [false, true] {
                let mut shell = window_moving(2, &[0, 1], WIDE, moving);
                let named = shared(&shell);
                if apart {
                    send(&mut shell, Command::PopOutStream(named[stays]));
                    settle(&mut shell);
                }
                focus(&mut shell, &button(named[goes]));
                shell.key("ArrowRight");
                focus(&mut shell, &button(named[goes]));
                assert!(shell.ringed());
                end(&mut shell, named[goes]);
                settle(&mut shell);
                let expected = match apart {
                    true => BRING_BACK.to_owned(),
                    false => canvas_stop(&shell, named[stays]),
                };
                assert_eq!(keyboard_on(&shell), Some(expected), "{moving} {goes}");
            }
        }
    }
}
