//! The canvas after a stream had the whole screen: it lies as it did before,
//! or as it would if the window had never been as large as the monitor.
//!
//! The shell makes the window as large as the monitor after the state says
//! so, and gives it its size back after the state left the whole screen. The
//! tests do the same in the same order. Every size and number of streams, and
//! what the clock decides, is in `src/components/stream_canvas/tests.rs`.

mod common;

use common::Harness;
use common::canvas::{Bounds, canvas, cell, ended, exactly, opened_with, pictures, resize, send};
use parties_ui::Command;
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{StreamName, arrange, picture_ratio};

type Size = (u32, u32);

/// 16:9.
const WIDE: [Size; 1] = [MIXED[0]];
const MONITOR: Size = (1920, 1080);

/// `streams` streams of 16:9 in a window that never had the members panel.
fn opened(streams: usize, window: Size) -> Harness {
    let mut state = fixtures::glass_canvas(&Pictures::none(), streams);
    state.members_panel_open = false;
    opened_with(state, &WIDE, window)
}

fn cells(shell: &mut Harness) -> Vec<Bounds> {
    let streams = shell.model.canvas();
    streams.into_iter().map(|name| cell(shell, name)).collect()
}

/// The cells of a canvas on which nothing was before, where the canvas is.
fn fresh(shell: &mut Harness) -> Vec<Bounds> {
    let whole = exactly(shell, "stream-canvas");
    let ratio = picture_ratio(WIDE[0].0, WIDE[0].1);
    let ratios = vec![ratio; shell.model.canvas().len()];
    let layout = arrange(&ratios, (whole.2, whole.3), None);
    let placed = layout.cells.iter();
    placed
        .map(|cell| (whole.0 + cell.x, whole.1 + cell.y, cell.width, cell.height))
        .collect()
}

fn to_the_screen(shell: &mut Harness, stream: StreamName) {
    send(shell, Command::SetStreamFullscreen(Some(stream)));
    resize(shell, MONITOR);
}

fn back_to(shell: &mut Harness, window: Size) {
    send(shell, Command::SetStreamFullscreen(None));
    resize(shell, window);
}

/// The first stream goes to the whole screen and comes back to `window`:
/// everything is as it was.
fn there_and_back(shell: &mut Harness, window: Size, which: &str) {
    let told = shell.model.canvas_drawn_signal();
    let (before, cameras, drawn) = (
        cells(shell),
        told.get_untracked().camera_cells,
        pictures(shell),
    );
    let first = shell.model.canvas()[0];
    to_the_screen(shell, first);
    assert_eq!(
        told.get_untracked().camera_cells,
        cameras,
        "{which}: on the screen"
    );
    back_to(shell, window);
    assert_eq!(cells(shell), before, "{which}");
    assert_eq!(
        told.get_untracked().camera_cells,
        cameras,
        "{which}: the cameras"
    );
    assert_eq!(pictures(shell), drawn, "{which}: the pictures");
}

#[test]
fn two_streams_stay_one_over_the_other_after_the_members_panel_closed() {
    let mut shell = canvas(2, &WIDE, (1440, 900));
    send(&mut shell, Command::ToggleMembersPanel);
    let stacked = [(584.0, 120.0, 548.0, 308.0), (584.0, 436.0, 548.0, 308.0)];
    assert_eq!(cells(&mut shell), stacked);
    there_and_back(&mut shell, (1440, 900), "1440 by 900");
    assert_eq!(cells(&mut shell), stacked);
}

#[test]
fn two_streams_stay_one_over_the_other_in_a_small_window() {
    let mut shell = opened(2, (1020, 680));
    let before = cells(&mut shell);
    assert_eq!(before[0].0, before[1].0, "one over the other: {before:?}");
    there_and_back(&mut shell, (1020, 680), "1020 by 680");
}

#[test]
fn the_canvas_is_as_it_was_for_every_number_of_streams() {
    for window in [(1020, 680), (1440, 900)] {
        for streams in 2..=8 {
            let which = format!("{streams} at {window:?}");
            there_and_back(&mut opened(streams, window), window, &which);
        }
    }
}

#[test]
fn a_window_that_comes_back_in_steps_has_the_canvas_as_it_was() {
    let mut shell = opened(2, (1020, 680));
    let before = cells(&mut shell);
    let streams = shell.model.canvas();
    to_the_screen(&mut shell, streams[0]);
    // Another stream takes the screen, without the window in between.
    send(&mut shell, Command::SetStreamFullscreen(Some(streams[1])));
    send(&mut shell, Command::SetStreamFullscreen(None));
    for step in [(1920, 1040), (1500, 860), (1020, 680)] {
        resize(&mut shell, step);
    }
    assert_eq!(cells(&mut shell), before);
}

/// A minimised window may be told that it has no size at all.
#[test]
fn a_window_without_a_size_leaves_the_canvas_and_what_is_asked_for() {
    let window = (1920, 1080);
    let mut shell = opened(3, window);
    let told = shell.model.canvas_drawn_signal();
    let (before, cameras, drawn) = (
        cells(&mut shell),
        told.get_untracked().camera_cells,
        pictures(&shell),
    );
    let streams = shell.model.canvas();
    assert_eq!(cameras.len(), 3, "each has room for a camera");
    let minimised = |shell: &mut Harness, which: &str| {
        resize(shell, (0, 0));
        assert_eq!(told.get_untracked().camera_cells, cameras, "{which}");
        assert_eq!(pictures(shell), drawn, "{which}: the pictures");
        resize(shell, window);
        assert_eq!(cells(shell), before, "{which}");
        assert_eq!(told.get_untracked().camera_cells, cameras, "{which}: back");
    };
    minimised(&mut shell, "in the window");
    to_the_screen(&mut shell, streams[0]);
    resize(&mut shell, (0, 0));
    assert_eq!(told.get_untracked().camera_cells, cameras, "on the screen");
    send(&mut shell, Command::SetStreamFullscreen(None));
    minimised(&mut shell, "after the screen");

    // The first ends meanwhile: the others keep their own places until the
    // window is back.
    resize(&mut shell, (0, 0));
    let state = ended(&shell, streams[0]);
    shell.model.apply(state);
    shell.pass();
    let without: Vec<StreamName> = cameras
        .iter()
        .copied()
        .filter(|it| *it != streams[0])
        .collect();
    assert_eq!(told.get_untracked().camera_cells, without);
    resize(&mut shell, window);
    let expected = fresh(&mut shell);
    assert_eq!(cells(&mut shell), expected);
}

/// `change` puts other streams on the canvas while the first has the whole
/// screen: the window shows them as if it had never shown any before.
fn lies_afresh(change: fn(&mut Harness)) {
    let window = (1020, 680);
    let mut shell = opened(3, window);
    let first = shell.model.canvas()[0];
    to_the_screen(&mut shell, first);
    change(&mut shell);
    back_to(&mut shell, window);
    let expected = fresh(&mut shell);
    assert_eq!(cells(&mut shell), expected);
}

#[test]
fn a_stream_that_ends_beside_the_one_on_the_screen_leaves_the_rest_laid_out_afresh() {
    lies_afresh(|shell| {
        let state = ended(shell, shell.model.canvas()[2]);
        shell.model.apply(state);
        shell.pass();
        assert!(shell.model.full_screen().is_some());
    });
}

#[test]
fn a_stream_that_ends_on_the_screen_leaves_the_rest_laid_out_afresh() {
    lies_afresh(|shell| {
        let state = ended(shell, shell.model.canvas()[0]);
        shell.model.apply(state);
        shell.pass();
        assert_eq!(shell.model.full_screen(), None);
    });
}
