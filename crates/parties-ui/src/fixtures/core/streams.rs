//! Watching streams of the user's room, and sharing music into it.

use super::super::watched_stream;
use crate::{
    commands::Command,
    model::{
        CameraInset, CenterView, Corner, ShellState, StreamName, StreamSource, StreamView, View,
        has_room_beside,
    },
};

/// Whether the stream `name` is shared into the room the user is in: a
/// stream stays there.
pub(super) fn is_shared(state: &ShellState, name: StreamName) -> bool {
    let own = state.me.room.as_ref().map(|own| own.id);
    let mut rooms = state.voice_rooms.iter();
    rooms.any(|room| Some(room.id) == own && room.stream(name).is_some())
}

/// Shares what is chosen in the music menu. Where nothing is, the menu stays.
pub(super) fn start_music(state: &mut ShellState) {
    let menu = state.music_menu.as_ref();
    if menu.is_some_and(|menu| menu.chosen().is_some()) {
        state.music_menu = None;
        if state.me.room.is_some() {
            state.me.streams.set(StreamSource::Music, true);
        }
    }
}

/// Answers a command about a watched stream. The small picture of a camera
/// rests in `camera_corner` on every stream that comes.
pub(super) fn apply(state: &mut ShellState, command: Command, camera_corner: &mut Corner) {
    match command {
        Command::WatchStream(owner, source) => watch(state, (owner, source)),
        Command::AddStream(name) => add(state, name),
        Command::LeaveStream(name) => state.watching.retain(|view| view.name() != name),
        Command::CloseStream => leave_canvas(state),
        Command::SetStreamDiagnostics(name, open) => {
            with(state, name, |view| {
                view.diagnostics_open = open && !view.popped_out;
            });
        }
        Command::SetStreamMuted(name, muted) => {
            with(state, name, |view| view.muted = muted && view.has_sound);
        }
        Command::SetStreamVolume(name, volume) => {
            with(state, name, |view| {
                view.volume = volume.clamp(0, StreamView::VOLUME_MAX);
            });
        }
        // The window draws the stream alone; making the window as large as
        // its screen is the shell's.
        Command::SetStreamFullscreen(None) => state.watching.full_screen = None,
        Command::SetStreamFullscreen(Some(name)) => {
            let in_view = state.center == CenterView::Room
                && matches!(state.switcher.view, View::Party(_))
                && state.party_settings.is_none();
            if in_view && state.watching.on_canvas().any(|view| view.name() == name) {
                state.watching.full_screen = Some(name);
            }
        }
        // The window on the screen is the shell's; the state says that the
        // stream is in one of its own.
        Command::PopOutStream(name) => {
            if state.watching.get(name).is_none() {
                return;
            }
            for view in &mut state.watching.streams {
                view.popped_out = view.name() == name;
                view.diagnostics_open &= !view.popped_out;
            }
            state.watching.retain(|_| true);
        }
        Command::ReturnStream(name) => with(state, name, |view| view.popped_out = false),
        Command::ReturnStreams => {
            for view in &mut state.watching.streams {
                view.popped_out = false;
            }
        }
        Command::SetStreamCameraShown(name, shown) => {
            with_camera(state, name, |inset| inset.hidden = !shown);
        }
        Command::MoveStreamCamera(name, corner) => {
            *camera_corner = corner;
            with_camera(state, name, |inset| inset.corner = corner);
        }
        _ => {}
    }
    follow_cameras(state, *camera_corner);
}

fn with(state: &mut ShellState, name: StreamName, change: impl FnOnce(&mut StreamView)) {
    if let Some(view) = state.watching.get_mut(name) {
        change(view);
    }
}

fn with_camera(state: &mut ShellState, name: StreamName, change: impl FnOnce(&mut CameraInset)) {
    with(state, name, |view| {
        if let Some(inset) = &mut view.camera {
            change(inset);
        }
    });
}

/// The tiles of the room come back, and what is in a window of its own
/// stays there.
pub(super) fn leave_canvas(state: &mut ShellState) {
    state.watching.retain(|view| view.popped_out);
}

/// Puts a stream in the place of all that is on the canvas.
fn watch(state: &mut ShellState, name: StreamName) {
    if !is_shared(state, name) {
        return;
    }
    state.center = CenterView::Room;
    let watching = &mut state.watching;
    let alone = watching.on_canvas().map(StreamView::name).eq([name]);
    if alone || watching.get(name).is_some_and(|view| view.popped_out) {
        return;
    }
    let apart = watching.apart().count();
    if watching.get(name).is_none() && !has_room_beside(apart) {
        return;
    }
    let filled = watching.full_screen.is_some();
    watching.retain(|view| view.popped_out || view.name() == name);
    watching.canvas += 1;
    if watching.get(name).is_none() {
        come(state, name);
    }
    state.watching.full_screen = filled.then_some(name);
}

/// Adds a stream at the end of the canvas.
fn add(state: &mut ShellState, name: StreamName) {
    if state.watching.on_canvas().next().is_none() {
        watch(state, name);
        return;
    }
    if !is_shared(state, name) {
        return;
    }
    state.center = CenterView::Room;
    if has_room_beside(state.watching.streams.len()) && state.watching.get(name).is_none() {
        come(state, name);
    }
}

fn come(state: &mut ShellState, (owner, source): StreamName) {
    state.watching.streams.push(watched_stream(owner, source));
}

/// The camera of who shares a screen is a small picture on it, unless it is
/// watched itself.
fn follow_cameras(state: &mut ShellState, corner: Corner) {
    let names: Vec<StreamName> = state
        .watching
        .streams
        .iter()
        .map(StreamView::name)
        .collect();
    for (owner, source) in names {
        let camera = (owner, StreamSource::Camera);
        let drawn = source == StreamSource::Screen
            && is_shared(state, camera)
            && state.watching.get(camera).is_none();
        with(state, (owner, source), |view| {
            view.camera = drawn.then(|| {
                view.camera.unwrap_or(CameraInset {
                    hidden: false,
                    corner,
                })
            });
        });
    }
}
