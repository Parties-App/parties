//! Headless tests of the keyboard on several streams: one stop of Tab for all
//! the pictures, the arrows between them, and the bar of the one it is on
//! (`stream_presses_keys` has what a key presses, `stream_overlays` a stream
//! that is alone).

mod common;

use common::canvas::{canvas, canvas_in, cell, exactly, opened_with, pictures, send};
use common::{Harness, all_close, on_cell, presses::*, strip};
use lurq::node::color::Color;
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{CameraInset, Corner, StreamName};
use parties_ui::{Command, theme::Tokens};

fn wide(streams: usize) -> Harness {
    canvas(streams, &MIXED[..1], SIZES[0])
}

fn stop(stream: StreamName) -> String {
    on_cell("stream-stop", stream)
}

/// Goes on with Tab until the keyboard is on a picture.
fn tab_to_the_canvas(shell: &mut Harness) -> String {
    for _ in 0..80 {
        shell.key("Tab");
        shell.pass();
        if let Some(on) = keyboard_on(shell).filter(|on| on.starts_with("stream-stop-")) {
            return on;
        }
    }
    panic!("Tab does not come to a picture");
}

fn press(shell: &mut Harness, key: &str) -> Option<String> {
    shell.key(key);
    shell.pass();
    keyboard_on(shell)
}

#[test]
fn tab_comes_to_the_first_picture_and_later_to_the_one_it_was_on() {
    let mut shell = wide(4);
    let streams = shell.model.canvas();
    assert_eq!(tab_to_the_canvas(&mut shell), stop(streams[0]));
    assert_eq!(press(&mut shell, "ArrowDown"), Some(stop(streams[2])));
    // Out of the canvas and round the window once.
    shell.keys("Tab", true);
    let on = keyboard_on(&shell).unwrap_or_default();
    assert!(!on.starts_with("stream-"), "{on} is on the canvas still");
    assert_eq!(tab_to_the_canvas(&mut shell), stop(streams[2]));
}

/// The four of two rows, and one that is as high as both.
#[test]
fn the_arrows_go_to_the_nearest_picture_on_their_side_and_not_round() {
    let mut shell = wide(4);
    let named = shell.model.canvas();
    tab_to_the_canvas(&mut shell);
    for (key, index) in [
        ("ArrowLeft", 0),
        ("ArrowUp", 0),
        ("ArrowRight", 1),
        ("ArrowRight", 1),
        ("ArrowDown", 3),
        ("ArrowDown", 3),
        ("ArrowLeft", 2),
        ("ArrowUp", 0),
        ("End", 3),
        ("End", 3),
        ("Home", 0),
        ("Home", 0),
    ] {
        assert_eq!(press(&mut shell, key), Some(stop(named[index])), "{key}");
    }
    // 16:9 over 21:9 with a phone beside both.
    let state = fixtures::glass_canvas(&Pictures::none(), 3);
    let mut shell = opened_with(state, &MIXED[..3], SIZES[0]);
    let named = shell.model.canvas();
    let (first, last) = (cell(&mut shell, named[0]), cell(&mut shell, named[2]));
    assert!(last.0 > first.0 + first.2 && last.3 > first.3);
    tab_to_the_canvas(&mut shell);
    for (key, index) in [
        ("ArrowRight", 2),
        ("ArrowUp", 2),
        ("ArrowDown", 2),
        ("ArrowLeft", 0),
        ("ArrowDown", 1),
        ("ArrowRight", 2),
    ] {
        assert_eq!(press(&mut shell, key), Some(stop(named[index])), "{key}");
    }
}

#[test]
fn enter_and_space_put_the_picture_on_the_whole_screen() {
    for key in ["Enter", " "] {
        let mut shell = wide(3);
        let named = shell.model.canvas();
        tab_to_the_canvas(&mut shell);
        press(&mut shell, "End");
        press(&mut shell, key);
        assert_eq!(shell.model.full_screen(), Some(named[2].into()), "{key:?}");
        assert_eq!(shell.model.canvas(), named);
    }
}

/// Tab goes through the bar of the picture, control by control, and on to the
/// strip; and back the same way. What the bars of the others have is no stop.
#[test]
fn tab_goes_from_a_picture_through_its_bar_to_the_strip_and_back() {
    let mut state = fixtures::glass_canvas(&Pictures::none(), 2);
    for view in &mut state.watching.streams {
        view.camera = Some(CameraInset {
            hidden: false,
            corner: Corner::TopRight,
        });
        view.diagnostics_open = true;
    }
    let mut shell = opened_with(state, &MIXED[..1], SIZES[0]);
    let named = shell.model.canvas();
    tab_to_the_canvas(&mut shell);
    press(&mut shell, "End");
    let controls = [
        "stream-back",
        "stream-mute",
        "stream-volume",
        "stream-camera-toggle",
        "stream-diagnostics-toggle",
        "stream-pop-out",
        "stream-fullscreen",
    ];
    let slider = format!("{}-slider", on_cell("stream-volume", named[1]));
    let name = |what: &str| match what {
        "stream-volume" => slider.clone(),
        _ => on_cell(what, named[1]),
    };
    for what in controls {
        assert_eq!(press(&mut shell, "Tab"), Some(name(what)));
    }
    let on = press(&mut shell, "Tab").unwrap_or_default();
    assert!(on.starts_with("strip-stream-"), "{on} is in the strip");
    for what in controls.into_iter().rev() {
        shell.keys("Tab", true);
        shell.pass();
        assert_eq!(keyboard_on(&shell), Some(name(what)));
    }
    shell.keys("Tab", true);
    assert_eq!(keyboard_on(&shell), Some(stop(named[1])));
    shell.keys("Tab", true);
    let on = keyboard_on(&shell).unwrap_or_default();
    assert!(!on.starts_with("stream-"), "{on} is on the canvas still");
}

/// Eight streams are nine stops at the most: a picture, its controls and the
/// strip.
#[test]
fn eight_streams_are_no_more_stops_than_one() {
    let mut shell = wide(8);
    let first = tab_to_the_canvas(&mut shell);
    assert_eq!(first, stop(shell.model.canvas()[0]));
    let mut stops = 1;
    while !press(&mut shell, "Tab").is_some_and(|on| on.starts_with("strip-")) {
        stops += 1;
        assert!(stops <= 8, "{:?}", keyboard_on(&shell));
    }
}

/// Whether an edge in `color` is drawn as large as `id` is.
fn ring_around(shell: &mut Harness, id: &str, color: Color) -> bool {
    let (x, y, width, height) = exactly(shell, id);
    shell.quads().iter().any(|quad| {
        let border = quad.border.as_ref().and_then(|border| border.top.as_ref());
        border.is_some_and(|border| border.color == color)
            && all_close(
                &[quad.x, quad.y, quad.width, quad.height],
                &[x, y, width, height],
            )
    })
}

/// The picture the keyboard is on has its chip, its bar and the ring, which is
/// on the control once the keyboard is in the bar.
#[test]
fn a_picture_with_the_keyboard_has_the_ring_and_its_bar() {
    let mut shell = wide(3);
    let named = shell.model.canvas();
    let color = Tokens::for_light(shell.model.snapshot().light).focus_ring;
    let shown = |shell: &mut Harness| -> Vec<bool> {
        let bars = named.iter().map(|stream| on_cell("stream-bar", *stream));
        bars.map(|id| shell.tree.get_element_by_id(&id).is_some())
            .collect()
    };
    let ringed = |shell: &mut Harness| -> Vec<bool> {
        let rings = named.iter().map(|stream| on_cell("stream-ring", *stream));
        rings.map(|id| ring_around(shell, &id, color)).collect()
    };
    let before = pictures(&shell);
    assert_eq!(shown(&mut shell), [false; 3]);
    tab_to_the_canvas(&mut shell);
    press(&mut shell, "End");
    settle(&mut shell);
    assert_eq!(shown(&mut shell), [false, false, true]);
    assert_eq!(ringed(&mut shell), [false, false, true]);
    // 2 inside the cell, over all that lies there.
    let around = cell(&mut shell, named[2]);
    let ring = exactly(&mut shell, &on_cell("stream-ring", named[2]));
    let expected = (
        around.0 + 2.0,
        around.1 + 2.0,
        around.2 - 4.0,
        around.3 - 4.0,
    );
    assert_eq!(ring, expected);
    press(&mut shell, "Tab");
    settle(&mut shell);
    assert_eq!(shown(&mut shell), [false, false, true]);
    assert_eq!(ringed(&mut shell), [false; 3], "it is on the control");
    assert_eq!(pictures(&shell), before, "no picture is another one");
}

/// Where the keyboard goes when its picture goes, taken off or ended.
#[test]
fn the_picture_in_its_place_has_the_keyboard_next() {
    for moving in [false, true] {
        let takes = |shell: &mut Harness, stream| send(shell, Command::LeaveStream(stream));
        for goes in [takes, end] {
            for in_bar in [false, true] {
                let mut shell = canvas_in(moving, 4, &MIXED[..1], SIZES[0]);
                let named = shell.model.canvas();
                tab_to_the_canvas(&mut shell);
                press(&mut shell, "ArrowRight");
                if in_bar {
                    press(&mut shell, "Tab");
                    assert_eq!(keyboard_on(&shell), Some(on_cell("stream-back", named[1])));
                }
                goes(&mut shell, named[1]);
                settle(&mut shell);
                assert_eq!(keyboard_on(&shell), Some(stop(named[2])));
                press(&mut shell, "End");
                goes(&mut shell, named[3]);
                settle(&mut shell);
                assert_eq!(keyboard_on(&shell), Some(stop(named[2])), "the last one");
                // One that is alone has no stop: the keyboard is in its bar.
                goes(&mut shell, named[2]);
                settle(&mut shell);
                assert_eq!(keyboard_on(&shell), Some(on_cell("stream-back", named[0])));
            }
            // It stays, and is alone now.
            let mut shell = canvas_in(moving, 2, &MIXED[..1], SIZES[0]);
            let named = shell.model.canvas();
            tab_to_the_canvas(&mut shell);
            goes(&mut shell, named[1]);
            settle(&mut shell);
            assert_eq!(keyboard_on(&shell), Some(on_cell("stream-back", named[0])));
        }
    }
}

/// A narrow cell has no bar: Tab goes on to the strip.
#[test]
fn tab_passes_a_picture_that_has_no_room_for_a_bar() {
    let state = fixtures::glass_canvas(&Pictures::none(), 3);
    let mut shell = opened_with(state, &[(1280, 720), (320, 1280), (1280, 720)], (1020, 520));
    let named = shell.model.canvas();
    assert!(cell(&mut shell, named[1]).2 < 80.0);
    strip::focus(&mut shell, &stop(named[1]));
    let on = press(&mut shell, "Tab").unwrap_or_default();
    assert!(on.starts_with("strip-stream-"), "{on} is in the strip");
}

/// The strip and the ring of the keyboard leave the pointer alone: a stop on a
/// picture takes no press.
#[test]
fn the_stops_take_no_pointer() {
    let mut shell = wide(2);
    let named = shell.model.canvas();
    let (x, y, width, height) = cell(&mut shell, named[0]);
    let at = (x + width * 0.4, y + height * 0.5);
    shell.move_to(at);
    press_here(&mut shell, at);
    assert_eq!(shell.model.full_screen(), None, "a single press is nothing");
    assert!(
        shell
            .tree
            .get_element_by_id(&on_cell("stream-bar", named[0]))
            .is_some()
    );
}

/// What a screen reader is told of the canvas.
#[cfg(feature = "mcp")]
#[test]
fn the_canvas_is_a_group_and_each_picture_is_called_what_it_is() {
    let mut shell = canvas(4, &MIXED[..1], SIZES[0]);
    let mut said = |id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id).expect("the element");
        element.description(what)
    };
    assert_eq!(said("stream-canvas", "a11y_role").as_deref(), Some("group"));
    let name = said("stream-canvas", "a11y_name");
    assert_eq!(name.as_deref(), Some("Streams you watch"));
    let state = shell.model.snapshot();
    let me = state.me.user;
    for (owner, source) in shell.model.canvas() {
        let member = state.voice_rooms[0].members.iter();
        let name = member.clone().find(|member| member.user == owner);
        let name = &name.expect("in the room").name;
        let expected = match (owner == me, source.slug()) {
            (true, "camera") => "Your camera".to_owned(),
            (true, _) => "Your screen".to_owned(),
            (false, "camera") => format!("Camera of {name}"),
            (false, _) => format!("Screen of {name}"),
        };
        let id = stop((owner, source));
        let element = shell.tree.get_element_by_id_mut(&id).expect("the stop");
        assert_eq!(element.description("a11y_name"), Some(expected));
    }
}
