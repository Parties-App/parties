//! Headless tests of what lies on a picture beside others: how large the chip
//! and the bar are, which of their parts give way, and that nothing lies over
//! another or reaches out of its cell.
//!
//! The rule itself is tested with every threshold where it stands
//! (`components/stream_view/on_picture.rs`); here a cell is brought to exactly
//! such a size and looked at.

mod common;

use std::time::{Duration, Instant};

use common::audit::{is_in, nodes};
use common::canvas::{canvas, cell, exactly, opened_with, resize, send};
use common::{Harness, all_close, on_cell, presses::window_moving};
use parties_ui::Command;
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{CANVAS_GAP, CameraInset, Corner, ShellState, StreamName, StreamSource};

/// What of the window of 1440 by 900 with both panels is not the canvas.
const BESIDE_THE_CANVAS: (f32, f32) = (608.0, 276.0);

/// A row of pictures in cells of exactly this size.
fn row_of(state: impl Fn(usize) -> ShellState, (width, height): (u32, u32)) -> Harness {
    // As many as make the canvas as wide as the window has it at the least.
    let count = (2..8).find(|count| count * width + 8 * (count - 1) >= 412);
    let count = count.unwrap_or(8);
    let gaps = CANVAS_GAP * (count - 1) as f32;
    let canvas = ((count * width) as f32 + gaps, height as f32);
    let size = (
        canvas.0 + BESIDE_THE_CANVAS.0,
        canvas.1 + BESIDE_THE_CANVAS.1,
    );
    let size = (size.0 as u32, size.1 as u32);
    let mut shell = opened_with(state(count as usize), &[(width, height)], size);
    let first = shell.model.canvas()[0];
    let found = cell(&mut shell, first);
    assert_eq!((found.2, found.3), (width as f32, height as f32));
    shell
}

fn plain(count: usize) -> ShellState {
    fixtures::glass_canvas(&Pictures::none(), count)
}

fn point_at(shell: &mut Harness, stream: StreamName) {
    let (x, y, width, height) = cell(shell, stream);
    shell.move_to((x + width * 0.4, y + height * 0.55));
    shell.pass();
}

fn size_of(shell: &mut Harness, what: &str, stream: StreamName) -> Option<(f32, f32)> {
    let id = on_cell(what, stream);
    shell.tree.get_element_by_id(&id)?;
    let (.., width, height) = exactly(shell, &id);
    Some((width, height))
}

/// Which of the controls that may give way the bar of a cell has, in the order
/// of the design: back, sound, volume, diagnostics, own window, full screen.
fn controls(shell: &mut Harness, stream: StreamName) -> String {
    let all = [
        ("stream-back", 'b'),
        ("stream-mute", 'm'),
        ("stream-volume", 'v'),
        ("stream-diagnostics-toggle", 'd'),
        ("stream-pop-out", 'p'),
        ("stream-fullscreen", 'f'),
    ];
    let has = all.into_iter().filter(|(what, _)| {
        let size = size_of(shell, what, stream);
        size.is_some_and(|(width, _)| width > 0.0)
    });
    has.map(|(_, letter)| letter).collect()
}

#[test]
fn the_bar_gives_its_controls_up_by_the_width_of_the_cell() {
    for (width, height, expected) in [
        (350, 160, "bmvdpf"),
        (349, 160, "bmvdpf"),
        (244, 137, "bmvdpf"),
        (243, 137, "bmdpf"),
        (176, 99, "bmdpf"),
        (175, 99, "bmpf"),
        (144, 81, "bmpf"),
        (143, 81, "bmf"),
        (112, 63, "bmf"),
        (111, 63, "mf"),
        (80, 48, "mf"),
        (79, 48, ""),
        (80, 47, ""),
    ] {
        let mut shell = row_of(plain, (width, height));
        let stream = shell.model.canvas()[0];
        point_at(&mut shell, stream);
        let found = controls(&mut shell, stream);
        assert_eq!(found, expected, "{width} by {height}");
        let large = (width, height) == (350, 160);
        let bar = size_of(&mut shell, "stream-bar", stream);
        let (inset, high, side) = if large {
            (12.0, 46.0, 34.0)
        } else {
            (6.0, 36.0, 28.0)
        };
        let expected = (!expected.is_empty()).then_some((width as f32 - 2.0 * inset, high));
        assert_eq!(bar, expected, "{width} by {height}");
        if bar.is_none() {
            continue;
        }
        let last = size_of(&mut shell, "stream-fullscreen", stream);
        assert_eq!(last, Some((side, side)), "{width} by {height}");
        let number = size_of(&mut shell, "stream-volume-value", stream);
        assert_eq!(number.is_some(), large, "{width} by {height}: the number");
        if let Some((slider, _)) = size_of(&mut shell, "stream-volume", stream) {
            let within = (56.0..=112.0).contains(&slider);
            assert!(within, "{width} by {height}: the slider is {slider}");
        }
    }
}

#[test]
fn the_chip_is_small_in_a_small_cell_and_away_in_a_low_one() {
    let said = |size: (u32, u32)| {
        let mut shell = row_of(plain, size);
        let stream = shell.model.canvas()[0];
        point_at(&mut shell, stream);
        let id = on_cell("stream-view-owner", stream);
        let name = shell.tree.get_element_by_id(&id).is_some();
        let live = texts_in(&shell, &on_cell("stream-view", stream));
        (name, live.iter().any(|text| text == "Live"))
    };
    assert_eq!(said((400, 160)), (true, true));
    assert_eq!(said((400, 159)), (true, false));
    assert_eq!(said((139, 78)), (true, false));
    assert_eq!(said((139, 77)), (false, false));
}

/// Alone on the canvas a stream keeps the large size at every size of the
/// window.
#[test]
fn a_stream_alone_has_the_large_bar_in_a_small_window() {
    let mut shell = canvas(1, &MIXED[..1], (1020, 430));
    let stream = shell.model.canvas()[0];
    let (.., height) = cell(&mut shell, stream);
    assert!(height < 160.0, "{height}");
    point_at(&mut shell, stream);
    let bar = size_of(&mut shell, "stream-bar", stream);
    assert_eq!(bar.map(|(_, height)| height), Some(46.0));
}

/// The texts that are drawn in the element `id`.
fn texts_in(shell: &Harness, id: &str) -> Vec<String> {
    let nodes = nodes(&shell.tree);
    let drawn = (0..nodes.len()).filter(|&index| is_in(&nodes, index, id) && !nodes[index].dropped);
    drawn
        .filter_map(|index| nodes[index].text.clone())
        .collect()
}

/// How many of the graphs of the card have a line in it.
fn lines(shell: &mut Harness, stream: StreamName) -> usize {
    let card = on_cell("stream-diagnostics", stream);
    let texts = texts_in(shell, &card);
    let keys = shell.model.snapshot().diagnostics;
    let graphs = &keys.card(stream).expect("its numbers").graphs;
    let labels = graphs.iter().map(|graph| graph.label);
    labels
        .filter(|label| texts.iter().any(|text| text == label))
        .count()
}

/// The card of `stream` is open, in cells of this size.
fn with_card(size: (u32, u32)) -> (Harness, StreamName) {
    let mut shell = row_of(plain, size);
    let stream = shell.model.canvas()[0];
    send(&mut shell, Command::SetStreamDiagnostics(stream, true));
    shell.move_to((2.0, 2.0));
    (shell, stream)
}

#[test]
fn the_diagnostics_card_is_full_short_or_away_by_the_size_of_the_cell() {
    for (width, height, card, count) in [
        (796, 302, Some(532.0), None),
        (795, 302, Some(281.0), None),
        (545, 302, Some(281.0), None),
        (544, 302, Some(184.0), Some(4)),
        (545, 301, Some(184.0), Some(4)),
        (350, 186, Some(184.0), Some(4)),
        (350, 185, Some(184.0), Some(3)),
        (350, 166, Some(184.0), Some(3)),
        (350, 165, Some(184.0), Some(2)),
        (272, 153, Some(184.0), Some(3)),
        (258, 144, Some(184.0), Some(3)),
        (258, 143, Some(184.0), Some(2)),
        (258, 124, Some(184.0), Some(2)),
        (258, 123, None, None),
        (257, 144, None, None),
    ] {
        let at = format!("{width} by {height}");
        let (mut shell, stream) = with_card((width, height));
        let found = size_of(&mut shell, "stream-diagnostics", stream);
        assert_eq!(found.map(|(width, _)| width), card, "{at}");
        if let Some(count) = count {
            assert_eq!(lines(&mut shell, stream), count, "{at}");
            let high = found.map(|(_, height)| height);
            assert_eq!(high, Some(36.0 + 20.0 * count as f32), "{at}");
        }
        let view = shell.model.watched(stream).expect("watched");
        assert!(view.diagnostics_open, "{at}: it stays on");
    }
}

/// The card is there without the pointer, and is the same one with it.
#[test]
fn a_card_keeps_its_size_and_its_place_under_the_pointer() {
    for size in [(800, 302), (545, 302), (350, 196), (272, 153)] {
        let (mut shell, stream) = with_card(size);
        let card = on_cell("stream-diagnostics", stream);
        let before = exactly(&mut shell, &card);
        point_at(&mut shell, stream);
        assert!(size_of(&mut shell, "stream-bar", stream).is_some());
        assert_eq!(exactly(&mut shell, &card), before, "{size:?}");
        // The chip gives way to it, 6 apart at the least.
        let chip = exactly(&mut shell, &on_cell("stream-chip", stream));
        assert!(
            chip.0 + chip.2 + 6.0 <= before.0,
            "{size:?}: {chip:?} {before:?}"
        );
    }
}

/// A card that has no room is there again once it has.
#[test]
fn a_card_comes_back_with_the_room_for_it() {
    let mut shell = canvas(8, &MIXED[..1], (1020, 640));
    let stream = shell.model.canvas()[0];
    send(&mut shell, Command::SetStreamDiagnostics(stream, true));
    assert_eq!(size_of(&mut shell, "stream-diagnostics", stream), None);
    resize(&mut shell, (1440, 900));
    assert!(size_of(&mut shell, "stream-diagnostics", stream).is_some());
}

/// The first line says how often it froze, and the card closes by its button.
#[test]
fn the_short_card_says_how_often_the_stream_froze_and_closes() {
    let (mut shell, stream) = with_card((350, 196));
    let id = on_cell("stream-diagnostics", stream);
    assert_eq!(shell.text(&format!("{id}-freezes")), "1 freeze");
    let (x, y, width, height) = exactly(&mut shell, &format!("{id}-close"));
    assert_eq!((width, height), (20.0, 20.0));
    shell.click_at((x + width / 2.0, y + height / 2.0));
    let view = shell.model.watched(stream).expect("watched");
    assert!(!view.diagnostics_open);
}

/// The short card does not lie over the line that says why there is no picture,
/// with the pointer or without, and is there once the line is gone.
#[test]
fn the_line_of_a_problem_goes_before_the_short_card() {
    for (size, fits) in [
        ((412, 232), false),
        ((272, 153), false),
        ((412, 280), true),
        ((800, 302), true),
    ] {
        let (mut shell, stream) = with_card(size);
        let card = "stream-diagnostics";
        assert!(size_of(&mut shell, card, stream).is_some());
        let says = |shell: &mut Harness, problem: &str| {
            let mut state = shell.model.snapshot();
            for view in &mut state.watching.streams {
                view.problem = problem.to_owned();
            }
            shell.model.apply(state);
            shell.pass();
            shell.pass();
            shell.pass();
        };
        says(
            &mut shell,
            "This stream arrives, but its pictures cannot be shown.",
        );
        let there = |shell: &mut Harness| size_of(shell, card, stream).is_some();
        assert_eq!(there(&mut shell), fits, "{size:?}");
        point_at(&mut shell, stream);
        assert_eq!(there(&mut shell), fits, "{size:?} under the pointer");
        let line = exactly(&mut shell, &on_cell("stream-problem", stream));
        if fits && size.0 < 545 {
            let card = exactly(&mut shell, &on_cell(card, stream));
            assert!(card.1 + card.3 <= line.1, "{size:?}: {card:?} {line:?}");
        }
        says(&mut shell, "");
        assert!(there(&mut shell), "{size:?}: the line is gone");
    }
}

/// Where the words `said` are drawn, with where they end below.
fn words(shell: &Harness, said: &str) -> Option<(f32, f32)> {
    let nodes = nodes(&shell.tree);
    let words = nodes.iter().find(|it| it.text.as_deref() == Some(said))?;
    Some((words.rect.y, words.rect.y + words.rect.h))
}

/// Over the small bar a tooltip would lie on the card, so there it stands below:
/// in the lowest row of the least window too, over the strip. The large bar has
/// it above.
#[test]
fn the_tooltips_of_a_small_bar_stand_below_it() {
    let buttons = [
        ("stream-mute", "Mute the stream"),
        ("stream-diagnostics-toggle", "Diagnostics"),
        ("stream-pop-out", "Show in a window of its own"),
        ("stream-fullscreen", "Full screen"),
    ];
    for (count, size) in [(8, (1440, 900)), (8, (1020, 640)), (2, (1440, 900))] {
        let all: Vec<usize> = (0..count).collect();
        let mut shell = window_moving(count, &all, size, true);
        let named = shell.model.canvas();
        for stream in [named[count / 2 - 1], named[count - 1]] {
            for (button, said) in buttons {
                point_at(&mut shell, stream);
                let button = on_cell(button, stream);
                if shell.tree.get_element_by_id(&button).is_none() {
                    continue;
                }
                let (_, top, _, height) = exactly(&mut shell, &on_cell("stream-bar", stream));
                let (x, y, wide, high) = exactly(&mut shell, &button);
                shell.move_to((x + wide / 2.0, y + high / 2.0));
                shell.advance(1000);
                // A tooltip waits for the pointer to rest.
                let rested = Instant::now() + Duration::from_secs(1);
                shell.tree.tick_timers_at(rested);
                shell.advance(1000);
                let place = words(&shell, said);
                let place = place.unwrap_or_else(|| panic!("no {said:?} at {size:?}"));
                let below = place.0 >= top + height;
                let above = place.1 <= top;
                assert_eq!((below, above), (count == 8, count == 2), "{said} {size:?}");
            }
        }
    }
}

/// Every screen has the camera of its owner.
fn with_cameras(count: usize) -> ShellState {
    let mut state = plain(count);
    for view in &mut state.watching.streams {
        view.camera = (view.source == StreamSource::Screen).then_some(CameraInset {
            hidden: false,
            corner: Corner::BottomRight,
        });
    }
    state
}

/// In a cell without room for it nobody asks for the camera, and there is no
/// button for it.
#[test]
fn a_camera_is_drawn_asked_for_and_offered_from_480_by_210() {
    for (size, has_room) in [
        ((480, 210), true),
        ((479, 210), false),
        ((480, 209), false),
        ((800, 209), false),
    ] {
        let mut shell = row_of(with_cameras, size);
        let stream = shell.model.canvas()[0];
        assert_eq!(stream.1, StreamSource::Screen);
        point_at(&mut shell, stream);
        let drawn = size_of(&mut shell, "stream-camera", stream).is_some();
        let offered = size_of(&mut shell, "stream-camera-toggle", stream).is_some();
        let asked = shell
            .model
            .canvas_drawn_signal()
            .get_untracked()
            .camera_cells;
        let found = [drawn, offered, asked.contains(&stream)];
        assert_eq!(found, [has_room; 3], "{size:?}");
    }
}

/// A line that says why there is no picture keeps to the room between the chip
/// and the bar, and goes while there is none.
#[test]
fn the_line_of_a_problem_keeps_out_of_the_way_of_the_chip_and_the_bar() {
    let problem = |count: usize| {
        let mut state = plain(count);
        for view in &mut state.watching.streams {
            view.problem = "No picture".to_owned();
        }
        state
    };
    for (size, stays) in [((400, 225), true), ((272, 153), true), ((151, 85), false)] {
        let mut shell = row_of(problem, size);
        let stream = shell.model.canvas()[0];
        let id = on_cell("stream-problem", stream);
        let drawn = |shell: &mut Harness| {
            let node = nodes(&shell.tree).into_iter();
            let mut node = node.filter(|node| node.id.as_deref() == Some(id.as_str()));
            node.next().filter(|node| !node.dropped).map(|n| n.rect)
        };
        assert!(drawn(&mut shell).is_some(), "{size:?}: without the pointer");
        point_at(&mut shell, stream);
        let line = drawn(&mut shell);
        assert_eq!(line.is_some(), stays, "{size:?}");
        if let Some(line) = line {
            let chip = exactly(&mut shell, &on_cell("stream-view-owner", stream));
            let bar = exactly(&mut shell, &on_cell("stream-bar", stream));
            assert!(line.y >= chip.1 + chip.3, "{size:?}: over the chip");
            assert!(line.y + line.h <= bar.1, "{size:?}: over the bar");
        }
    }
}

/// There is an edge around the ground while there is no picture, none around a
/// picture, and what lies on it keeps its place when the first one comes.
#[test]
fn only_a_stream_without_a_picture_has_an_edge() {
    let mut state = plain(2);
    for stream in state
        .voice_rooms
        .iter_mut()
        .flat_map(|room| &mut room.streams)
    {
        // A still is a picture too.
        (stream.preview, stream.preview_before) = (None, None);
    }
    let mut shell = opened_with(state, &MIXED[..1], (1440, 900));
    let stream = shell.model.canvas()[0];
    let edged = |shell: &mut Harness| {
        let (x, y, width, height) = cell(shell, stream);
        shell.quads().iter().any(|quad| {
            let edge = quad.border.as_ref().and_then(|border| border.top.as_ref());
            edge.is_some_and(|edge| edge.width > 0.0 && edge.color.a() > 0)
                && all_close(
                    &[quad.x, quad.y, quad.width, quad.height],
                    &[x, y, width, height],
                )
        })
    };
    point_at(&mut shell, stream);
    let back = on_cell("stream-back", stream);
    let place = exactly(&mut shell, &back);
    assert!(!edged(&mut shell), "with a picture");
    shell.model.set_stream_surfaces(Default::default());
    shell.pass();
    shell.pass();
    assert!(edged(&mut shell), "without one");
    assert_eq!(exactly(&mut shell, &back), place);
}

/// Everything on a picture that a press or the eye goes to.
const PARTS: [&str; 10] = [
    "stream-back",
    "stream-mute",
    "stream-volume",
    "stream-volume-value",
    "stream-watching",
    "stream-camera-toggle",
    "stream-diagnostics-toggle",
    "stream-pop-out",
    "stream-fullscreen",
    "stream-diagnostics",
];

#[test]
fn no_two_things_on_a_picture_share_a_place_or_leave_it() {
    let mut looked_at = 0;
    for window in [(1440, 900), (1020, 640), (1920, 1080)] {
        for (count, sizes) in (1..=8).flat_map(|count| [(count, &MIXED[..1]), (count, &MIXED)]) {
            let mut shell = opened_with(with_cameras(count), sizes, window);
            for stream in shell.model.canvas() {
                send(&mut shell, Command::SetStreamDiagnostics(stream, true));
                point_at(&mut shell, stream);
                let at = format!("{stream:?} of {count} at {window:?}");
                let around = cell(&mut shell, stream);
                let parts = PARTS.iter().chain(&["stream-view-owner"]);
                let places: Vec<_> = parts
                    .filter(|what| {
                        let size = size_of(&mut shell, what, stream);
                        size.is_some_and(|(width, height)| width > 0.0 && height > 0.0)
                    })
                    .collect();
                let places: Vec<_> = places
                    .into_iter()
                    .map(|what| (what, exactly(&mut shell, &on_cell(what, stream))))
                    .collect();
                for (index, (what, (x, y, width, height))) in places.iter().enumerate() {
                    let inside = *x >= around.0
                        && *y >= around.1
                        && x + width <= around.0 + around.2 + 0.01
                        && y + height <= around.1 + around.3 + 0.01;
                    assert!(inside, "{at}: {what} leaves the cell");
                    for (other, area) in &places[index + 1..] {
                        let apart = x + width <= area.0 + 0.01
                            || area.0 + area.2 <= x + 0.01
                            || y + height <= area.1 + 0.01
                            || area.1 + area.3 <= y + 0.01;
                        assert!(apart, "{at}: {what} lies over {other}");
                    }
                }
                looked_at += places.len();
            }
        }
    }
    assert!(looked_at > 500, "{looked_at} were looked at");
}
