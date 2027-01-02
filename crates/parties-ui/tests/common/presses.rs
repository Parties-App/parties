//! Presses on the buttons that change what is watched, for the test files
//! that look at which of them count: what the place under the pointer says it
//! does, and a mouse, a finger and a key that do what a hand does.

use std::time::Instant;

use lurq::app::events::{MouseButton, TouchPhase};
use parties_ui::{
    Command, ShellModel,
    model::{MAX_WATCHED, RoomStream, ShellState, StreamName, StreamSource, StreamView, Watching},
    view_model::watched::STAYS_OPEN,
};

use super::{
    Harness, audit,
    canvas::Bounds,
    on_cell,
    strip::{focus, later, over, point, strip, wheel, whole, words},
};

pub type At = (f32, f32);

pub const SIZES: [(u32, u32); 2] = [(1440, 900), (1020, 640)];

/// The buttons in the bar of a stream.
pub const BAR: [&str; 5] = [
    "stream-back",
    "stream-mute",
    "stream-diagnostics-toggle",
    "stream-pop-out",
    "stream-fullscreen",
];

/// The button on the canvas that brings back what is in a window of its own.
pub const BRING_BACK: &str = "stream-return";

/// What a place in the window says a press there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Watch(StreamName),
    Add(StreamName),
    Stop(StreamName),
    Return(StreamName),
    ReturnAll,
    PopOut(StreamName),
    Fill(StreamName),
    Mute(StreamName, bool),
    /// The diagnostics on the picture of a stream.
    Diagnose(StreamName, bool),
    /// Those of a share of the user, over the room.
    DiagnoseShare(StreamSource, bool),
}

impl Does {
    /// What it asks the window for.
    pub fn command(self) -> Command {
        match self {
            Self::Watch((owner, source)) => Command::WatchStream(owner, source),
            Self::Add(stream) => Command::AddStream(stream),
            Self::Stop(stream) => Command::LeaveStream(stream),
            Self::Return(stream) => Command::ReturnStream(stream),
            Self::ReturnAll => Command::ReturnStreams,
            Self::PopOut(stream) => Command::PopOutStream(stream),
            Self::Fill(stream) => Command::SetFullscreen(Some(stream.into())),
            Self::Mute(stream, muted) => Command::SetStreamMuted(stream, muted),
            Self::Diagnose(stream, open) => Command::SetStreamDiagnostics(stream, open),
            Self::DiagnoseShare(source, open) => {
                Command::SetShareDiagnostics(open.then_some(source))
            }
        }
    }

    /// Whether it changes which streams are watched, or where.
    pub const fn changes_watching(self) -> bool {
        matches!(
            self,
            Self::Watch(_)
                | Self::Add(_)
                | Self::Stop(_)
                | Self::Return(_)
                | Self::ReturnAll
                | Self::PopOut(_)
        )
    }

    /// What is watched after it.
    pub fn to(self, watched: &[StreamName]) -> Vec<StreamName> {
        let mut watched = watched.to_vec();
        match self {
            Self::Watch(stream) => watched = vec![stream],
            Self::Add(stream) => watched.push(stream),
            Self::Stop(stream) => watched.retain(|name| *name != stream),
            _ => {}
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

/// `stream` is watched no more and shared still, as when the party lets nobody
/// watch it.
pub fn leave(shell: &mut Harness, stream: StreamName) {
    let mut state = shell.model.snapshot();
    state.watching.retain(|view| view.name() != stream);
    shell.model.apply(state);
    at_rest(shell);
}

/// The user shares a screen, which is the first stream of the room.
pub fn share_too(shell: &mut Harness) -> StreamName {
    let mut state = shell.model.snapshot();
    let own = (state.me.user, StreamSource::Screen);
    let streams = &mut state.voice_rooms[0].streams;
    let share = RoomStream {
        owner: own.0,
        source: own.1,
        ..streams[0].clone()
    };
    streams.insert(0, share);
    state.me.streams.set(own.1, true);
    shell.model.apply(state);
    settle(shell);
    own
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
pub fn under(shell: &mut Harness, at: At) -> Option<(String, Bounds)> {
    let ids = shared(shell).into_iter().flat_map(|stream| {
        let picture = on_cell("stream-view", stream);
        [tile(stream), room_tile(stream), picture]
    });
    let id = ids.into_iter().find(|id| holds(shell, id, at))?;
    let bounds = shell.bounds(&id);
    Some((id, bounds))
}

/// The stream whose picture is at `at`.
pub fn picture_at(shell: &mut Harness, at: At) -> Option<StreamName> {
    let there = under(shell, at).map(|(id, _)| id);
    let here = |stream: &StreamName| there == Some(on_cell("stream-view", *stream));
    shell.model.canvas().into_iter().find(here)
}

/// What a press may change: what is watched, where and how, and whether the
/// diagnostics of a share of the user are open.
#[derive(Clone, Debug, PartialEq)]
pub struct Shows {
    pub watching: Watching,
    pub share: Option<StreamSource>,
}

impl Shows {
    pub fn of(model: &ShellModel) -> Self {
        let state = model.snapshot();
        Self {
            watching: state.watching,
            share: state.diagnostics.share.map(|share| share.source),
        }
    }
}

/// What the button `what` in the bar of `stream` does.
fn does_in_bar(shell: &Harness, what: &str, stream: StreamName) -> Option<Does> {
    let watching = shell.model.snapshot().watching;
    let view = watching.get(stream)?;
    match what {
        "stream-back" => Some(Does::Stop(stream)),
        "stream-mute" => view.has_sound.then_some(Does::Mute(stream, !view.muted)),
        "stream-diagnostics-toggle" => Some(Does::Diagnose(stream, !view.diagnostics_open)),
        "stream-pop-out" => Some(Does::PopOut(stream)),
        "stream-fullscreen" => Some(Does::Fill(stream)),
        other => panic!("{other} is no button of the bar"),
    }
}

/// The button of the tile of `stream` in the room that is about the user's own
/// share.
pub fn own_diagnostics(stream: StreamName) -> String {
    format!("{}-diagnostics", room_tile(stream))
}

fn does_with_the_share(shell: &Harness, (_, source): StreamName) -> Does {
    let open = shell.model.snapshot().diagnostics.share;
    let is_open = open.is_some_and(|share| share.source == source);
    Does::DiagnoseShare(source, !is_open)
}

fn drawn_at(shell: &mut Harness, id: &str, at: At) -> bool {
    holds(shell, id, at) && shell.exists(id)
}

/// Whether `at` is in the strip, and not on one of its arrows.
fn on_the_tiles(shell: &mut Harness, at: At) -> bool {
    let arrows = ["strip-back", "strip-more"];
    holds(shell, "stream-strip", at) && !arrows.iter().any(|id| holds(shell, id, at))
}

/// What is said at `at` that a press there does, as it is drawn now.
pub fn said_at(shell: &mut Harness, at: At) -> Option<Does> {
    let (streams, watched) = (shared(shell), watched(shell));
    if watched.is_empty() {
        let me = shell.model.snapshot().me.user;
        let mut tiles = streams.into_iter();
        let there = tiles.find(|stream| holds(shell, &room_tile(*stream), at))?;
        if there.0 != me {
            return Some(Does::Watch(there));
        }
        let says = holds(shell, &own_diagnostics(there), at);
        return says.then(|| does_with_the_share(shell, there));
    }
    if drawn_at(shell, BRING_BACK, at) {
        return Some(Does::ReturnAll);
    }
    for stream in shell.model.canvas() {
        for what in BAR {
            if drawn_at(shell, &on_cell(what, stream), at) {
                return does_in_bar(shell, what, stream);
            }
        }
    }
    if !on_the_tiles(shell, at) {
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
    // With nothing on the canvas the whole tile is "Watch".
    let anywhere = shell.model.canvas().is_empty() && !on_show;
    if !anywhere && !holds(shell, &format!("{id}-button"), at) {
        return None;
    }
    match on_show {
        true if says("Bring it back") => Some(Does::Return(stream)),
        true => says("Stop watching").then_some(Does::Stop(stream)),
        false => says("Watch").then_some(Does::Watch(stream)),
    }
}

/// What a tap at `at` does: what is said there, and with nothing on the canvas
/// a tile of the strip is "Watch" also while it says nothing.
pub fn tapped_at(shell: &mut Harness, at: At) -> Option<Does> {
    if let Some(said) = said_at(shell, at) {
        return Some(said);
    }
    let watched = watched(shell);
    let in_strip = !watched.is_empty() && on_the_tiles(shell, at);
    if !in_strip || !shell.model.canvas().is_empty() || watched.len() == MAX_WATCHED {
        return None;
    }
    let mut others = shared(shell).into_iter();
    let there = others.find(|stream| !watched.contains(stream) && holds(shell, &tile(*stream), at));
    there.map(Does::Watch)
}

/// The exact name of what has the keyboard, with the stream it is of.
pub fn keyboard_on(shell: &Harness) -> Option<String> {
    let focused = shell.tree.focused_element()?.node_id();
    let nodes = audit::nodes(&shell.tree);
    let index = nodes.iter().position(|node| node.node == focused)?;
    Some(audit::name(&nodes, index))
}

/// The stop of the keyboard on the picture of `stream`, beside others.
pub fn picture_stop(stream: StreamName) -> String {
    on_cell("stream-stop", stream)
}

/// Where the keyboard comes to on the canvas when it comes to `stream`: to the
/// picture, or to the first button of the bar where the stream is alone.
pub fn canvas_stop(shell: &Harness, stream: StreamName) -> String {
    if shell.model.canvas().len() > 1 {
        picture_stop(stream)
    } else {
        on_cell("stream-back", stream)
    }
}

/// Brings the keyboard to the button `what` in the bar of `stream` with Tab.
/// Returns whether there is room for it.
pub fn tab_to(shell: &mut Harness, what: &str, stream: StreamName) -> bool {
    let starts = ["stream-stop", "stream-stand-in-first", "stream-back"];
    let mut starts = starts.map(|id| on_cell(id, stream)).into_iter();
    let Some(start) = starts.find(|id| shell.exists(id)) else {
        return false;
    };
    focus(shell, &start);
    at_rest(shell);
    // The ring of the keyboard shows once a key moved it.
    shell.key("Tab");
    shell.keys("Tab", true);
    at_rest(shell);
    let on = |shell: &Harness| keyboard_on(shell) == Some(on_cell(what, stream));
    // The picture itself, the buttons and the slider.
    for _ in 0..BAR.len() + 2 {
        if on(shell) {
            break;
        }
        shell.key("Tab");
        at_rest(shell);
    }
    on(shell)
}

/// The stream of the button the keyboard is on, and what the button does.
pub fn said_by_the_keyboard(shell: &Harness) -> Option<Does> {
    let on = keyboard_on(shell)?;
    if on == BRING_BACK {
        return Some(Does::ReturnAll);
    }
    let (watched, apart) = (watched(shell), shell.model.popped_out());
    let me = shell.model.snapshot().me.user;
    let of = |stream: StreamName| {
        let id = tile(stream);
        if on == format!("{id}-add") {
            (watched.len() < MAX_WATCHED).then_some(Does::Add(stream))
        } else if on == format!("{id}-button") {
            Some(match watched.contains(&stream) {
                true if apart.contains(&stream) => Does::Return(stream),
                true => Does::Stop(stream),
                false => Does::Watch(stream),
            })
        } else if on == own_diagnostics(stream) {
            Some(does_with_the_share(shell, stream))
        } else if on == room_tile(stream) {
            (stream.0 != me).then_some(Does::Watch(stream))
        } else if on == picture_stop(stream) {
            Some(Does::Fill(stream))
        } else {
            let mut bar = BAR.into_iter();
            let what = bar.find(|what| on == on_cell(what, stream))?;
            does_in_bar(shell, what, stream)
        }
    };
    shared(shell).into_iter().find_map(of)
}
