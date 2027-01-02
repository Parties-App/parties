//! Several streams on the canvas: a cell for each, which shares nothing with
//! another, and pictures that stay the same ones whatever comes and goes.
//!
//! How the cells lie is tested with the rule (`model/canvas/tests.rs`).

mod common;

use std::collections::HashSet;

use common::audit::{is_in, name, nodes};
use common::canvas::{canvas, cell, ended, exactly, pictures, send};
use common::{Harness, all_close, on_cell};
use lurq::app::events::MouseButton;
use parties_ui::Command;
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{MAX_WATCHED, StreamName, StreamSource, arrange, picture_ratio};

/// The sizes of the window the canvas is looked at in.
const SIZES: [(u32, u32); 2] = [(1440, 900), (1020, 640)];

fn wide(streams: usize) -> Harness {
    canvas(streams, &MIXED[..1], SIZES[0])
}

fn names(shell: &Harness) -> Vec<StreamName> {
    shell.model.canvas()
}

fn has(shell: &mut Harness, id: &str) -> bool {
    shell.tree.get_element_by_id(id).is_some()
}

/// A point of a cell on which nothing lies.
fn point_of(shell: &mut Harness, name: StreamName) -> (f32, f32) {
    let (x, y, width, height) = cell(shell, name);
    (x + width * 0.4, y + height * 0.55)
}

fn point_at(shell: &mut Harness, name: StreamName) {
    let at = point_of(shell, name);
    shell.move_to(at);
    shell.pass();
}

fn press(shell: &mut Harness, (x, y): (f32, f32)) {
    shell.tree.mouse_down(x, y, MouseButton::Left);
    shell.tree.mouse_up(x, y, MouseButton::Left);
    shell.pass();
}

#[test]
fn every_stream_has_the_cell_the_rule_gives_it() {
    for (count, sizes) in [
        (1, &MIXED[..1]),
        (2, &MIXED[..1]),
        (5, &MIXED[..]),
        (8, &MIXED[..]),
    ] {
        let sizes: Vec<(u32, u32)> = sizes.iter().cycle().take(count).copied().collect();
        let ratios: Vec<f32> = sizes.iter().map(|(w, h)| picture_ratio(*w, *h)).collect();
        let mut shell = canvas(count, &sizes, SIZES[0]);
        let names = names(&shell);
        assert_eq!(names.len(), count);
        let mut previous = None;
        for window in SIZES {
            shell.tree.resize(window.0, window.1);
            shell.pass();
            shell.pass();
            let whole = exactly(&mut shell, "stream-canvas");
            let layout = arrange(&ratios, (whole.2, whole.3), previous.as_ref());
            for (name, expected) in names.iter().zip(&layout.cells) {
                let found = cell(&mut shell, *name);
                let found = [found.0 - whole.0, found.1 - whole.1, found.2, found.3];
                let expected = [expected.x, expected.y, expected.width, expected.height];
                let at = format!("{count} at {window:?}");
                assert!(all_close(&found, &expected), "{at}: {found:?} {expected:?}");
            }
            assert_eq!(pictures(&shell).len(), count);
            previous = layout.arrangement;
        }
    }
}

/// What of the elements in `cell` that are drawn reaches out of it. What a
/// card scrolls is cut off by the card.
fn outside(shell: &Harness, cell: &str) -> Vec<String> {
    let nodes = nodes(&shell.tree);
    let around = nodes.iter().find(|node| node.id.as_deref() == Some(cell));
    let around = around.expect("the cell").rect;
    let within = (0..nodes.len()).filter(|&index| is_in(&nodes, index, cell));
    let drawn = within.filter(|&index| {
        let node = &nodes[index];
        !node.dropped && !node.scrolls && node.width() > 0.0
    });
    drawn
        .filter(|&index| !nodes[index].rect.is_within(&around))
        .map(|index| format!("{} {:?}", name(&nodes, index), nodes[index].rect))
        .collect()
}

#[test]
fn what_lies_on_a_picture_stays_in_its_cell() {
    for window in SIZES {
        for count in [1, 2, 3, 4, 8] {
            let mut shell = canvas(count, &MIXED, window);
            for stream in names(&shell) {
                for card in [false, true] {
                    send(&mut shell, Command::SetStreamDiagnostics(stream, card));
                    shell.move_to((2.0, 2.0));
                    point_at(&mut shell, stream);
                    let cell = on_cell("stream-view", stream);
                    let outside = outside(&shell, &cell);
                    let at = format!("{cell} of {count} at {window:?}, card: {card}");
                    assert!(outside.is_empty(), "{at}: {outside:#?}");
                    // The two ends of the bar are as far from its edges
                    // wherever it is. What a small cell has of it is in
                    // `stream_on_picture`.
                    let has_bar = has(&mut shell, &on_cell("stream-bar", stream));
                    let (.., width, height) = exactly(&mut shell, &cell);
                    assert_eq!(has_bar, width >= 80.0 && height >= 48.0, "{at}");
                    if !has_bar {
                        continue;
                    }
                    let bar = exactly(&mut shell, &on_cell("stream-bar", stream));
                    // The narrowest have no way back.
                    let first = ["stream-back", "stream-mute"].map(|id| on_cell(id, stream));
                    let first = first.iter().find(|id| has(&mut shell, id));
                    let first = exactly(&mut shell, first.expect("a control"));
                    let last = exactly(&mut shell, &on_cell("stream-fullscreen", stream));
                    let is_large = count == 1 || width >= 350.0 && height >= 160.0;
                    let (side, expected) = if is_large {
                        (34.0, [14.0, 6.0])
                    } else {
                        (28.0, [4.0, 4.0])
                    };
                    assert_eq!((first.2, last.2), (side, side), "{at}");
                    let edges = [first.0 - bar.0, bar.0 + bar.2 - last.0 - last.2];
                    assert!(all_close(&edges, &expected), "{at}: {edges:?}");
                }
            }
        }
    }
}

#[test]
fn only_the_stream_under_the_pointer_shows_its_controls() {
    let mut shell = wide(3);
    let streams = names(&shell);
    for pointed in &streams {
        point_at(&mut shell, *pointed);
        for name in &streams {
            for what in ["stream-bar", "stream-view-owner"] {
                assert_eq!(
                    has(&mut shell, &on_cell(what, *name)),
                    name == pointed,
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn no_two_elements_of_the_canvas_have_one_name() {
    let mut shell = wide(4);
    for name in names(&shell) {
        send(&mut shell, Command::SetStreamDiagnostics(name, true));
    }
    for name in names(&shell) {
        point_at(&mut shell, name);
        let mut seen = HashSet::new();
        for id in nodes(&shell.tree).into_iter().filter_map(|node| node.id) {
            assert!(
                !id.starts_with("stream-") || seen.insert(id.clone()),
                "two are called {id}"
            );
        }
        let card = on_cell("stream-diagnostics", name);
        assert!(has(&mut shell, &card), "every stream has a card of its own");
    }
}

#[test]
fn a_slider_moves_the_volume_of_its_own_stream() {
    let mut shell = wide(2);
    let [first, second] = names(&shell)[..] else {
        panic!("two streams")
    };
    let volume = |shell: &Harness, name| shell.model.watched(name).expect("watched").volume;
    let before = volume(&shell, first);
    point_at(&mut shell, second);
    let slider = format!("{}-slider", on_cell("stream-volume", second));
    let (x, y, width, height) = exactly(&mut shell, &slider);
    let at = (x + width * 0.2, y + height / 2.0);
    shell.move_to(at);
    press(&mut shell, at);
    assert!(volume(&shell, second) < 80);
    assert_eq!(volume(&shell, first), before);
    // The state says the same: the command named the stream.
    let watching = shell.model.snapshot().watching;
    assert_eq!(
        watching.get(second).map(|view| view.volume),
        Some(volume(&shell, second))
    );
    let mute = on_cell("stream-mute", second);
    let (x, y, width, height) = exactly(&mut shell, &mute);
    shell.move_to((x + width / 2.0, y + height / 2.0));
    press(&mut shell, (x + width / 2.0, y + height / 2.0));
    assert!(shell.model.watched(second).is_some_and(|view| view.muted));
    assert!(shell.model.watched(first).is_some_and(|view| !view.muted));
}

#[test]
fn a_picture_that_stays_is_the_same_one_whatever_comes_and_goes() {
    let mut shell = wide(4);
    let streams = names(&shell);
    let before = pictures(&shell);
    assert_eq!(before.len(), 4);
    let same = |shell: &Harness, stay: &[StreamName], when: &str| {
        let now = pictures(shell);
        for name in stay {
            let id = on_cell("stream-live", *name);
            assert!(now.contains_key(&id), "{id} has no picture: {when}");
            assert_eq!(now.get(&id), before.get(&id), "{id}: {when}");
        }
    };
    // One leaves, and another comes in its place at the end.
    send(&mut shell, Command::LeaveStream(streams[1]));
    let three = [streams[0], streams[2], streams[3]];
    same(&shell, &three, "one left");
    send(&mut shell, Command::AddStream(streams[1]));
    same(&shell, &three, "one came");
    // One fills the screen and comes back; the others were never away.
    send(&mut shell, Command::SetStreamFullscreen(Some(streams[2])));
    assert!(has(&mut shell, "stream-view"));
    assert!(!shell.exists("title-bar"), "the panels are not drawn");
    send(&mut shell, Command::SetStreamFullscreen(None));
    same(&shell, &three, "back from the whole screen");
    // One goes out to a window of its own, and one ends.
    send(&mut shell, Command::PopOutStream(streams[2]));
    same(&shell, &[streams[0], streams[3]], "one went out");
    let state = ended(&shell, streams[3]);
    shell.model.apply(state);
    shell.pass();
    same(&shell, &[streams[0]], "one ended");
    // Alone on the canvas it is the same one still.
    send(&mut shell, Command::LeaveStream(streams[1]));
    assert_eq!(names(&shell), [streams[0]]);
    same(&shell, &[streams[0]], "alone");
    let (canvas, only) = (
        exactly(&mut shell, "stream-canvas"),
        cell(&mut shell, streams[0]),
    );
    assert_eq!(canvas, only);
}

#[test]
fn a_cell_that_came_under_a_resting_pointer_waits_for_it_to_move() {
    let mut shell = wide(2);
    let [first, second] = names(&shell)[..] else {
        panic!("two streams")
    };
    let (x, y, width, height) = cell(&mut shell, first);
    // A point both cells have, before and after.
    let at = (x + width * 0.5, y + height * 0.5);
    shell.move_to(at);
    assert!(has(&mut shell, &on_cell("stream-bar", first)));
    send(&mut shell, Command::LeaveStream(first));
    shell.pass();
    let bar = on_cell("stream-bar", second);
    let (x, y, width, height) = cell(&mut shell, second);
    assert!(at.0 > x && at.0 < x + width && at.1 > y && at.1 < y + height);
    assert!(!has(&mut shell, &bar), "nobody pointed at it");
    shell.move_to((at.0 + 1.0, at.1));
    assert!(has(&mut shell, &bar), "the pointer moved");
}

#[test]
fn a_double_press_on_the_back_button_leaves_one_stream_and_opens_nothing() {
    let mut shell = wide(3);
    let streams = names(&shell);
    point_at(&mut shell, streams[0]);
    let (x, y, width, height) = exactly(&mut shell, &on_cell("stream-back", streams[0]));
    let at = (x + width / 2.0, y + height / 2.0);
    shell.move_to(at);
    press(&mut shell, at);
    press(&mut shell, at);
    shell.pass();
    assert_eq!(names(&shell), streams[1..]);
    assert_eq!(shell.model.full_screen(), None);
}

#[test]
fn streams_that_end_leave_alone_and_the_last_one_brings_the_tiles_back() {
    let mut shell = wide(2);
    let streams = names(&shell);
    let state = ended(&shell, streams[0]);
    shell.model.apply(state);
    shell.pass();
    assert!(!has(&mut shell, &on_cell("stream-view", streams[0])));
    assert!(has(&mut shell, &on_cell("stream-view", streams[1])));
    let state = ended(&shell, streams[1]);
    shell.model.apply(state);
    shell.pass();
    assert!(!shell.exists("stream-canvas"));
    assert!(shell.exists("room"), "the tiles of the room");
}

#[test]
fn a_canvas_whose_only_streams_are_in_own_windows_says_so_and_brings_them_back() {
    let mut shell = wide(1);
    let only = names(&shell)[0];
    send(&mut shell, Command::PopOutStream(only));
    assert!(shell.exists("stream-popped-out") && pictures(&shell).is_empty());
    shell.click("stream-return");
    assert_eq!(names(&shell), [only]);

    // Beside others it only leaves its cell to them.
    let mut shell = wide(2);
    let streams = names(&shell);
    send(&mut shell, Command::PopOutStream(streams[0]));
    assert!(!shell.exists("stream-popped-out"));
    assert_eq!(names(&shell), streams[1..]);
    send(&mut shell, Command::ReturnStream(streams[0]));
    assert_eq!(names(&shell), streams, "its place among them is kept");
}

/// Several streams in windows of their own, and none on the canvas.
#[test]
fn a_canvas_whose_streams_are_all_in_own_windows_counts_them_and_brings_all_back() {
    let mut shell = wide(3);
    let streams = names(&shell);
    let apart = |shell: &mut Harness, count: usize| {
        let mut state = shell.model.snapshot();
        for view in state.watching.streams.iter_mut().take(count) {
            view.popped_out = true;
        }
        shell.model.apply(state);
        shell.pass();
    };
    let said = |shell: &Harness| -> Vec<String> {
        let nodes = common::audit::nodes(&shell.tree);
        let texts = (0..nodes.len()).filter_map(|index| {
            let inside = common::audit::is_in(&nodes, index, "stream-popped-out");
            nodes[index].text.clone().filter(|_| inside)
        });
        texts.collect()
    };
    apart(&mut shell, 2);
    assert!(!shell.exists("stream-popped-out"), "one is on the canvas");
    apart(&mut shell, 3);
    let words = [
        "3 streams are in their own windows",
        "They stay on top of your other windows.",
        "Bring them back",
    ];
    assert_eq!(said(&shell), words);
    shell.click("stream-return");
    assert_eq!(names(&shell), streams, "all of them, where they stood");

    // The words for one.
    let mut shell = wide(1);
    apart(&mut shell, 1);
    let words = [
        "This stream is in its own window",
        "It stays on top of your other windows.",
        "Bring it back",
    ];
    assert_eq!(said(&shell), words);
}

/// The way back in the bar takes off its own stream. The room is behind the
/// last one only, wherever the others are.
#[cfg(feature = "mcp")]
#[test]
fn the_way_back_says_where_it_leads() {
    let called = |shell: &mut Harness, id: &str| {
        let element = shell.tree.get_element_by_id_mut(id).expect("the control");
        element.description("a11y_name").expect("a name")
    };
    let mut shell = wide(2);
    let streams = names(&shell);
    // Under the pointer, and in the stop that stands in for it.
    let stand_in = on_cell("stream-stand-in-first", streams[0]);
    let back = on_cell("stream-back", streams[0]);
    assert_eq!(called(&mut shell, &stand_in), "Stop watching");
    let (x, y, width, height) = cell(&mut shell, streams[0]);
    let mut at = (x + width / 2.0, y + height / 2.0);
    let mut moves = |shell: &mut Harness| {
        at.0 += 1.0;
        shell.move_to(at);
    };
    moves(&mut shell);
    assert_eq!(called(&mut shell, &back), "Stop watching");
    send(&mut shell, Command::PopOutStream(streams[1]));
    moves(&mut shell);
    assert_eq!(called(&mut shell, &back), "Stop watching");
    send(&mut shell, Command::LeaveStream(streams[1]));
    moves(&mut shell);
    assert_eq!(called(&mut shell, &back), "Back to the room");
    shell.move_to((2.0, 2.0));
    assert_eq!(called(&mut shell, &stand_in), "Back to the room");
}

#[test]
fn escape_leaves_the_whole_canvas_and_the_whole_screen_first() {
    let mut shell = wide(3);
    let streams = names(&shell);
    send(&mut shell, Command::SetStreamFullscreen(Some(streams[1])));
    shell.key("Escape");
    assert_eq!(names(&shell), streams);
    assert_eq!(shell.model.full_screen(), None);
    shell.key("Escape");
    assert!(shell.model.watching().is_empty());
}

#[test]
fn a_camera_lies_on_the_screen_of_its_owner_only_in_a_cell_with_room_for_it() {
    let state = |streams: usize| {
        let mut state = fixtures::glass_canvas(&Pictures::none(), streams);
        for view in &mut state.watching.streams {
            view.camera =
                (view.source == StreamSource::Screen).then_some(parties_ui::model::CameraInset {
                    hidden: false,
                    corner: parties_ui::model::Corner::BottomRight,
                });
        }
        state
    };
    for (count, has_room) in [(1, true), (2, true), (MAX_WATCHED, false)] {
        let mut shell = Harness::with(state(count));
        shell.pass();
        let first = names(&shell)[0];
        assert_eq!(
            has(&mut shell, &on_cell("stream-camera", first)),
            has_room,
            "{count}"
        );
        // The owner of the state is told which, and asks for no other.
        let told = shell
            .model
            .canvas_drawn_signal()
            .get_untracked()
            .camera_cells;
        assert_eq!(told.contains(&first), has_room, "{count}");
    }
}
