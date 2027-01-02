//! Headless tests of how several streams come and go: a picture that comes
//! grows into its cell, one that goes fades where it was and under the others,
//! and those that stay stand in their new places at once.
//!
//! How much of something is seen while it fades is no part of what a window
//! without a screen says; the steps of the motion are tested with the rule
//! (`theme/motion.rs`). What is told here is what is drawn, where, over what,
//! and until when.

mod common;

use common::canvas::{canvas, cell, pictures, send};
use common::{Harness, on_cell};
use lurq::layout::quad::{Quad, QuadContent};
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{ShellState, StreamName};
use parties_ui::{Command, ShellModel};

/// Somewhere inside every motion of a cell, in milliseconds.
const INSIDE: u64 = 60;

fn state(streams: usize) -> ShellState {
    fixtures::glass_canvas(&Pictures::none(), streams)
}

fn moving(streams: usize) -> Harness {
    let state = state(streams);
    let model = ShellModel::new(state.clone());
    model.set_stream_surfaces(fixtures::canvas_pictures(&state, &MIXED[..1]));
    Harness::on_model(model, true)
}

/// The live pictures that are drawn, from the lowest to the highest.
fn drawn(shell: &mut Harness) -> Vec<Quad> {
    let quads = shell.quads().into_iter();
    quads
        .filter(|quad| matches!(quad.content, QuadContent::Video { .. }))
        .collect()
}

fn is_at(quad: &Quad, (x, y, width, height): (f32, f32, f32, f32)) -> bool {
    let apart = [
        quad.x - x,
        quad.y - y,
        quad.width - width,
        quad.height - height,
    ];
    apart.iter().all(|by| by.abs() < 1.0)
}

#[test]
fn a_picture_that_goes_fades_at_its_old_place_under_those_that_stay() {
    for gone in 0..4 {
        let mut shell = moving(4);
        let named = shell.model.canvas();
        assert_eq!(drawn(&mut shell).len(), 4);
        let old = cell(&mut shell, named[gone]);
        send(&mut shell, Command::LeaveStream(named[gone]));
        shell.advance(INSIDE);
        let pictures = drawn(&mut shell);
        assert_eq!(pictures.len(), 4, "{gone} goes: it is there still");
        assert!(is_at(&pictures[0], old), "{gone} goes, and is the lowest");
        // The others are where they stay, at once.
        for stream in named.iter().filter(|name| **name != named[gone]) {
            let place = cell(&mut shell, *stream);
            let there = pictures[1..].iter().find(|quad| is_at(quad, place));
            assert!(there.is_some(), "{stream:?} glides");
        }
        shell.advance(75);
        assert_eq!(drawn(&mut shell).len(), 4, "{gone} goes for 140");
        shell.advance(10);
        shell.pass();
        assert_eq!(drawn(&mut shell).len(), 3, "{gone} is gone after 140");
    }
}

/// Several in a row, each while the one before still fades.
#[test]
fn pictures_that_go_one_after_the_other_all_fade_under_the_rest() {
    let mut shell = moving(8);
    let named = shell.model.canvas();
    for (count, gone) in [6, 1, 4].into_iter().enumerate() {
        let old = cell(&mut shell, named[gone]);
        send(&mut shell, Command::LeaveStream(named[gone]));
        shell.advance(20);
        let pictures = drawn(&mut shell);
        let leaving = count + 1;
        let (lower, upper) = pictures.split_at(leaving);
        assert!(lower.iter().any(|quad| is_at(quad, old)), "{gone} goes");
        for stream in shell.model.canvas() {
            let place = cell(&mut shell, stream);
            assert!(upper.iter().any(|quad| is_at(quad, place)), "{gone} goes");
        }
    }
}

/// It is out of the way at once: the pointer is on what lies there now, no
/// key comes to it and nobody asks for its camera.
#[test]
fn a_picture_that_goes_takes_neither_the_pointer_nor_the_keyboard() {
    let mut shell = moving(2);
    let named = shell.model.canvas();
    let (x, y, width, height) = cell(&mut shell, named[0]);
    send(&mut shell, Command::LeaveStream(named[0]));
    shell.advance(20);
    let gone = |what: &str| on_cell(what, named[0]);
    for what in ["stream-view", "stream-stop", "stream-bar"] {
        assert!(shell.tree.get_element_by_id(&gone(what)).is_none());
    }
    let cells = shell
        .model
        .canvas_drawn_signal()
        .get_untracked()
        .camera_cells;
    assert!(!cells.contains(&named[0]));
    shell.move_to((x + width * 0.4, y + height * 0.5));
    shell.move_to((x + width * 0.4 + 1.0, y + height * 0.5));
    let bar = on_cell("stream-bar", named[1]);
    assert!(shell.tree.get_element_by_id(&bar).is_some());
}

#[test]
fn a_picture_that_comes_grows_and_fades_in_and_the_others_stand_at_once() {
    let mut shell = moving(3);
    let named = shell.model.canvas();
    send(&mut shell, Command::LeaveStream(named[1]));
    shell.settle();
    let before = pictures(&shell);
    send(&mut shell, Command::AddStream(named[1]));
    shell.advance(INSIDE);
    let quads = drawn(&mut shell);
    let place = cell(&mut shell, named[1]);
    let comes: Vec<&Quad> = quads.iter().filter(|quad| quad.transform.a < 1.0).collect();
    assert_eq!(comes.len(), 1, "one comes");
    let scale = comes[0].transform.a;
    assert!(scale > 0.94 && scale < 1.0, "{scale}");
    for stream in [named[0], named[2]] {
        let place = cell(&mut shell, stream);
        let there = quads.iter().find(|quad| is_at(quad, place));
        assert!(there.is_some(), "it glides");
        let id = on_cell("stream-live", stream);
        assert_eq!(pictures(&shell).get(&id), before.get(&id));
    }
    shell.settle();
    let quads = drawn(&mut shell);
    assert!(quads.iter().any(|quad| is_at(quad, place)));
    assert!(quads.iter().all(|quad| quad.transform.a == 1.0));
}

/// The whole canvas comes with its place, as before: no picture of it by
/// itself.
#[test]
fn the_first_pictures_of_a_canvas_do_not_grow() {
    let mut shell = moving(3);
    let watched = shell.model.snapshot();
    let mut tiles = watched.clone();
    tiles.watching.streams.clear();
    shell.model.apply(tiles);
    shell.settle();
    assert!(shell.tree.get_element_by_id("stream-canvas").is_none());
    shell.model.apply(watched);
    shell.advance(INSIDE);
    let quads = drawn(&mut shell);
    assert_eq!(quads.len(), 3);
    assert!(quads.iter().all(|quad| quad.transform.a == 1.0));
}

/// With less motion a cell is there or gone at once.
#[test]
fn with_less_motion_pictures_come_and_go_at_once() {
    let mut shell = canvas(3, &MIXED[..1], (1440, 900));
    let named = shell.model.canvas();
    let whole = |shell: &mut Harness, count: usize| {
        let quads = drawn(shell);
        assert_eq!(quads.len(), count);
        assert!(quads.iter().all(|quad| quad.transform.a == 1.0));
    };
    send(&mut shell, Command::LeaveStream(named[0]));
    whole(&mut shell, 2);
    send(&mut shell, Command::AddStream(named[0]));
    whole(&mut shell, 3);
}

/// The bar and the chip of a cell come and go by themselves, those of one
/// while those of another do.
#[test]
fn each_picture_has_its_own_bar_come_and_go() {
    let mut shell = moving(2);
    let named = shell.model.canvas();
    let over = |shell: &mut Harness, stream: StreamName| {
        let (x, y, width, height) = cell(shell, stream);
        shell.move_to((x + width * 0.4, y + height * 0.5));
    };
    // Whether the bar of each is drawn, by its height.
    let bars = |shell: &mut Harness| -> Vec<bool> {
        let quads = shell.quads();
        named
            .iter()
            .map(|stream| {
                let (x, y, width, height) = cell(shell, *stream);
                quads.iter().any(|quad| {
                    (quad.height - 46.0).abs() < 0.01
                        && (quad.width - (width - 24.0)).abs() < 0.01
                        && quad.x > x
                        && (y..y + height).contains(&quad.y)
                })
            })
            .collect()
    };
    over(&mut shell, named[0]);
    shell.settle();
    assert_eq!(bars(&mut shell), [true, false]);
    over(&mut shell, named[1]);
    shell.advance(470);
    assert_eq!(bars(&mut shell), [true, true], "the first lingers for 480");
    shell.advance(20);
    shell.pass();
    assert_eq!(bars(&mut shell), [false, true]);
}
