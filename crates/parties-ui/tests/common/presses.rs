//! Presses on the buttons that change what is watched, for the test files
//! that look at which of them count: what the place under the pointer says it
//! does, and a mouse, a finger and a key that do what a hand does.

use std::time::Instant;

use lurq::app::events::{MouseButton, TouchPhase};
use parties_ui::{
    ShellModel,
    model::{MAX_WATCHED, RoomStream, ShellState, StreamName, StreamView},
    view_model::watched::STAYS_OPEN,
};

use super::{
    Harness, on_cell,
    strip::{later, over, point, strip, wheel, whole, words},
};

pub type At = (f32, f32);

pub const SIZES: [(u32, u32); 2] = [(1440, 900), (1020, 640)];

/// What a place in the window says a press there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Watch(StreamName),
    Add(StreamName),
    Stop(StreamName),
}

impl Does {
    /// What is watched after it.
    pub fn to(self, watched: &[StreamName]) -> Vec<StreamName> {
        let mut watched = watched.to_vec();
        match self {
            Self::Watch(stream) => watched = vec![stream],
            Self::Add(stream) => watched.push(stream),
            Self::Stop(stream) => watched.retain(|name| *name != stream),
        }
        watched
    }
}

pub fn name(stream: &RoomStream) -> StreamName {
    (stream.owner, stream.source)
}

/// The id of the tile of `stream` in the strip.
pub fn tile((owner, source): StreamName) -> String {
    format!("strip-stream-{}-{}", owner.0, source.slug())
}

/// The id of its tile in the room, where each member shares one.
pub fn room_tile((owner, _): StreamName) -> String {
    format!("stage-stream-{}", owner.0)
}

/// A room with `streams` streams, those at `watched` of them on the canvas.
fn room(streams: usize, watched: &[usize]) -> ShellState {
    let mut state = strip(streams, 1);
    let view = state.watching.streams[0].clone();
    let shared = &state.voice_rooms[0].streams;
    let views = watched.iter().map(|index| name(&shared[*index]));
    state.watching.streams = views
        .map(|(owner, source)| StreamView {
            owner,
            source,
            ..view.clone()
        })
        .collect();
    state
}

/// A still window of `size` on such a room.
pub fn window(streams: usize, watched: &[usize], size: (u32, u32)) -> Harness {
    window_moving(streams, watched, size, false)
}

pub fn window_moving(streams: usize, watched: &[usize], size: (u32, u32), moving: bool) -> Harness {
    let model = ShellModel::new(room(streams, watched));
    let mut shell = Harness::on_model_in(model, moving, size);
    settle(&mut shell);
    shell
}

/// The same window once more, long after what was done in it, with the pointer
/// in a corner.
pub fn anew(shell: &mut Harness, streams: usize, watched: &[usize]) {
    shell.tree.mouse_leave_window();
    shell.tree.mouse_move(1.0, 1.0);
    shell.model.apply(room(streams, watched));
    shell.tree.tick_timers_at(Instant::now() + STAYS_OPEN);
    settle(shell);
}

/// Draws what became of the last event: a still window until nothing in it
/// fades any more, and a moving one as it is right then. A list knows where
/// it takes a press for its scrollbar only once it is painted.
pub fn at_rest(shell: &mut Harness) {
    if shell.app.theme().reduced_motion() {
        settle(shell);
    } else {
        shell.pass();
        shell.pass();
        shell.quads();
    }
}

/// Draws until nothing in the window moves or fades any more. A still window
/// fades too, and has no clock but that of the wall before.
pub fn settle(shell: &mut Harness) {
    shell.clock.get_or_insert_with(Instant::now);
    shell.pass();
    shell.advance(1000);
    shell.advance(1000);
    shell.quads();
}

/// The streams of the room, in the order of the strip.
pub fn shared(shell: &Harness) -> Vec<StreamName> {
    let rooms = shell.model.snapshot().voice_rooms;
    rooms[0].streams.iter().map(name).collect()
}

pub fn watched(shell: &Harness) -> Vec<StreamName> {
    let watching = shell.model.snapshot().watching;
    watching.streams.iter().map(StreamView::name).collect()
}

/// `stream` ends, as the party says it.
pub fn end(shell: &mut Harness, stream: StreamName) {
    let mut state = shell.model.snapshot();
    state.voice_rooms[0].streams.retain(|it| name(it) != stream);
    state.watching.retain(|view| view.name() != stream);
    shell.model.apply(state);
    at_rest(shell);
}

/// Somebody begins to share `stream`, which stands at `place` then.
pub fn begin(shell: &mut Harness, stream: RoomStream, place: usize) {
    let mut state = shell.model.snapshot();
    state.voice_rooms[0].streams.insert(place, stream);
    shell.model.apply(state);
    at_rest(shell);
}

/// Turns the strip where the whole of the tile of `stream` cannot be seen.
pub fn turn_to(shell: &mut Harness, stream: StreamName) {
    let id = tile(stream);
    if !whole(shell, &id) {
        let (strip, tile) = (shell.bounds("stream-strip"), shell.bounds(&id));
        let to_the_middle = strip.0 + strip.2 / 2.0 - tile.0 - tile.2 / 2.0;
        wheel(shell, (to_the_middle, 0.0));
        settle(shell);
        assert!(whole(shell, &id), "{id} does not come into view");
    }
}

pub const MIDDLE: (f32, f32) = (0.5, 0.5);

/// Every window the sequences are tried in: how many streams, its size, and
/// what to call it.
pub fn windows() -> impl Iterator<Item = (usize, (u32, u32), String)> {
    let sizes = SIZES.into_iter();
    sizes.flat_map(|size| (3..=8).map(move |n| (n, size, format!("{n} streams at {size:?}"))))
}

/// Brings the pointer to the middle of `id`, and says where that is.
pub fn point_at(shell: &mut Harness, id: &str) -> At {
    let mut streams = shared(shell).into_iter();
    if let Some(stream) = streams.find(|stream| id.starts_with(&tile(*stream))) {
        turn_to(shell, stream);
        // A button at rest is not as wide as one that is offered.
        over(shell, &tile(stream));
        settle(shell);
    }
    let at = point(shell, id, MIDDLE);
    shell.move_to(at);
    later(shell);
    settle(shell);
    at
}

pub fn button(stream: StreamName) -> String {
    format!("{}-button", tile(stream))
}

pub fn add(stream: StreamName) -> String {
    format!("{}-add", tile(stream))
}

/// The left button goes down and up at `at`, where the pointer is already.
pub fn press_here(shell: &mut Harness, at: At) {
    shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
    shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
    at_rest(shell);
}

/// A finger taps `at`.
pub fn tap(shell: &mut Harness, at: At) {
    for phase in [TouchPhase::Start, TouchPhase::End] {
        shell.tree.finger(1, phase, at.0, at.1, None);
    }
    at_rest(shell);
}

/// `key` goes down, or is repeated by the system while it is held.
pub fn key_down(shell: &mut Harness, key: &str) {
    let code = if key == " " { "Space" } else { key };
    let (key, code) = (key.to_owned(), code.to_owned());
    shell.tree.key_down(key, code, false, false, false);
    at_rest(shell);
}

pub fn key_up(shell: &mut Harness, key: &str) {
    let code = if key == " " { "Space" } else { key };
    let (key, code) = (key.to_owned(), code.to_owned());
    shell.tree.key_up(key, code, false, false, false);
    at_rest(shell);
}

fn holds(shell: &mut Harness, id: &str, at: At) -> bool {
    let element = shell.tree.get_element_by_id_mut(id);
    let bounds = element.and_then(|element| element.bounds());
    bounds.is_some_and(|area| {
        (area.x..area.x + area.width).contains(&at.0)
            && (area.y..area.y + area.height).contains(&at.1)
    })
}

/// The tile or the picture of a stream at `at`, and where it stands.
pub fn under(shell: &mut Harness, at: At) -> Option<(String, At)> {
    let ids = shared(shell).into_iter().flat_map(|stream| {
        let picture = on_cell("stream-view", stream);
        [tile(stream), room_tile(stream), picture]
    });
    let id = ids.into_iter().find(|id| holds(shell, id, at))?;
    let (x, y, ..) = shell.bounds(&id);
    Some((id, (x, y)))
}

/// What is said at `at` that a press there does, as it is drawn now.
pub fn said_at(shell: &mut Harness, at: At) -> Option<Does> {
    let (streams, watched) = (shared(shell), watched(shell));
    if watched.is_empty() {
        let mut tiles = streams.into_iter();
        let there = tiles.find(|stream| holds(shell, &room_tile(*stream), at));
        return there.map(Does::Watch);
    }
    for stream in &watched {
        if holds(shell, &on_cell("stream-back", *stream), at) {
            return Some(Does::Stop(*stream));
        }
    }
    let arrows = ["strip-back", "strip-more"];
    if !holds(shell, "stream-strip", at) || arrows.iter().any(|id| holds(shell, id, at)) {
        return None;
    }
    let mut tiles = streams.into_iter();
    let stream = tiles.find(|stream| holds(shell, &tile(*stream), at))?;
    let (id, on_show) = (tile(stream), watched.contains(&stream));
    let words = words(shell, &id);
    let says = |word: &str| words.iter().any(|said| said == word);
    if says("Add") && holds(shell, &format!("{id}-add"), at) {
        return (watched.len() < MAX_WATCHED).then_some(Does::Add(stream));
    }
    if !holds(shell, &format!("{id}-button"), at) {
        return None;
    }
    match on_show {
        true => says("Stop watching").then_some(Does::Stop(stream)),
        false => says("Watch").then_some(Does::Watch(stream)),
    }
}

/// The stream of the button the keyboard is on, and what the button does.
pub fn said_by_the_keyboard(shell: &Harness) -> Option<Does> {
    let on = shell.focused()?;
    let watched = watched(shell);
    let of = |stream: StreamName| {
        let id = tile(stream);
        if on == format!("{id}-add") {
            (watched.len() < MAX_WATCHED).then_some(Does::Add(stream))
        } else if on == format!("{id}-button") {
            Some(match watched.contains(&stream) {
                true => Does::Stop(stream),
                false => Does::Watch(stream),
            })
        } else {
            (on == room_tile(stream)).then_some(Does::Watch(stream))
        }
    };
    shared(shell).into_iter().find_map(of)
}
