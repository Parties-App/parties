//! The canvas of the watched streams, as the tests look at it.

use std::collections::HashMap;

use lurq::core::NodeId;
use parties_ui::fixtures::{self, Pictures};
use parties_ui::model::{ShellState, StreamName};
use parties_ui::{Command, ShellModel};

use super::audit::nodes;
use super::{Harness, on_cell};

pub type Bounds = (f32, f32, f32, f32);

/// The model of `state` with a picture for each watched stream, of the sizes
/// `sizes`.
fn with_pictures(state: ShellState, sizes: &[(u32, u32)]) -> ShellModel {
    let model = ShellModel::new(state.clone());
    model.set_stream_surfaces(fixtures::canvas_pictures(&state, sizes));
    model
}

/// `streams` streams on the canvas, with pictures of the sizes `sizes`, in a
/// window that was opened in its usual size and is of the size `window` now.
pub fn canvas(streams: usize, sizes: &[(u32, u32)], window: (u32, u32)) -> Harness {
    canvas_in(false, streams, sizes, window)
}

/// The same, where what goes fades first if the window is `moving`.
pub fn canvas_in(
    moving: bool,
    streams: usize,
    sizes: &[(u32, u32)],
    window: (u32, u32),
) -> Harness {
    let state = fixtures::glass_canvas(&Pictures::none(), streams);
    let mut shell = Harness::on_model(with_pictures(state, sizes), moving);
    resize(&mut shell, window);
    shell
}

/// The canvas of `state` in a window that was opened in the size `window`.
pub fn opened_with(state: ShellState, sizes: &[(u32, u32)], window: (u32, u32)) -> Harness {
    opened_in(false, state, sizes, window)
}

pub fn opened_in(
    moving: bool,
    state: ShellState,
    sizes: &[(u32, u32)],
    window: (u32, u32),
) -> Harness {
    let mut shell = Harness::on_model_in(with_pictures(state, sizes), moving, window);
    shell.pass();
    shell
}

pub fn resize(shell: &mut Harness, window: (u32, u32)) {
    shell.tree.resize(window.0, window.1);
    shell.pass();
    shell.pass();
}

pub fn send(shell: &mut Harness, command: Command) {
    shell.model.dispatch(command);
    shell.pass();
    shell.pass();
}

/// The bounds of exactly the element `id`.
pub fn exactly(shell: &mut Harness, id: &str) -> Bounds {
    let element = shell.tree.get_element_by_id_mut(id);
    let bounds = element.and_then(|element| element.bounds());
    let bounds = bounds.unwrap_or_else(|| panic!("no element {id}"));
    (bounds.x, bounds.y, bounds.width, bounds.height)
}

pub fn cell(shell: &mut Harness, name: StreamName) -> Bounds {
    exactly(shell, &on_cell("stream-view", name))
}

/// The nodes of the live pictures in the window, by their names.
pub fn pictures(shell: &Harness) -> HashMap<String, NodeId> {
    let nodes = nodes(&shell.tree);
    let named = nodes
        .into_iter()
        .filter_map(|node| Some((node.id?, node.node)));
    named
        .filter(|(id, _)| id.starts_with("stream-live-"))
        .collect()
}

/// The state without what `name` shares: its owner stopped.
pub fn ended(shell: &Harness, name: StreamName) -> ShellState {
    let mut state = shell.model.snapshot();
    for room in &mut state.voice_rooms {
        room.streams
            .retain(|stream| (stream.owner, stream.source) != name);
    }
    state.watching.retain(|view| view.name() != name);
    state
}
