//! Watching streams of the user's room, and sharing into it.

use super::{
    super::{Pictures, camera_menu, music::music_menu, share_picker, watched_stream},
    close_menus,
};
use crate::{
    commands::Command,
    model::{
        CameraInset, CenterView, Corner, ShareKind, ShellState, StreamName, StreamSource,
        StreamView, View, WholeScreen, has_room_beside,
    },
};

/// Whether the stream `name` is shared into the room the user is in: a
/// stream stays there.
pub(super) fn is_shared(state: &ShellState, name: StreamName) -> bool {
    let own = state.me.room.as_ref().map(|own| own.id);
    let mut rooms = state.voice_rooms.iter();
    rooms.any(|room| Some(room.id) == own && room.stream(name).is_some())
}

/// The row of the Stream menu for `source`: stop it when it is live; else
/// ask what to share (a screen in the share dialog, a camera in the camera
/// menu, music in the music menu).
pub(super) fn choose(state: &mut ShellState, source: StreamSource) {
    // Streams go to a voice room; outside one there is nothing to start.
    let Some(room) = state.me.room.as_ref().map(|room| room.name.clone()) else {
        return;
    };
    if state.me.streams.is_live(source) {
        state.me.streams.set(source, false);
        return;
    }
    match source {
        StreamSource::Screen => {
            close_menus(state);
            // The fixture's pictures are loaded when the window starts; the
            // dialog opened from a click has none.
            state.share = Some(share_picker(&Pictures::none(), &room, ShareKind::Screen));
        }
        // A camera is a stream of its own, with a menu of its own.
        StreamSource::Camera => {
            close_menus(state);
            state.camera_menu = Some(camera_menu(&room, &state.video));
        }
        // Music has a menu of its own too: what plays it is chosen there.
        StreamSource::Music => {
            close_menus(state);
            state.music_menu = Some(music_menu(&room));
        }
    }
}

/// Turns a stream of the user on or off. A camera is chosen first, and seen on
/// a phone.
pub(super) fn toggle(state: &mut ShellState, source: StreamSource) {
    if source == StreamSource::Camera {
        choose(state, source);
    } else if state.me.room.is_some() {
        let live = state.me.streams.is_live(source);
        state.me.streams.set(source, !live);
    }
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
        Command::SetFullscreen(what) => fill_screen(state, what),
        // The window on the screen is the shell's; the state says that the
        // stream is in one of its own.
        Command::PopOutStream(name) => {
            with(state, name, |view| {
                view.popped_out = true;
                view.diagnostics_open = false;
            });
            state.watching.retain(|_| true);
        }
        Command::ReturnStream(name) => {
            with(state, name, |view| view.popped_out = false);
            super::activities::stream_opened(state);
        }
        Command::ReturnStreams => {
            super::activities::stream_opened(state);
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

/// Whether the middle of the window is the voice room.
pub(super) fn is_room_in_view(state: &ShellState) -> bool {
    state.center == CenterView::Room
        && matches!(state.switcher.view, View::Party(_))
        && state.party_settings.is_none()
}

/// One thing at a time has the whole screen.
fn fill_screen(state: &mut ShellState, what: Option<WholeScreen>) {
    let in_view = is_room_in_view(state);
    match what {
        None => {
            state.watching.full_screen = None;
            super::activities::leave_screen(state);
        }
        Some(_) if !in_view => {}
        Some(WholeScreen::Page(page)) => super::activities::fill_screen(state, page),
        Some(WholeScreen::Stream(name)) => {
            if state.watching.on_canvas().any(|view| view.name() == name) {
                state.watching.full_screen = Some(name);
                super::activities::stream_opened(state);
            }
        }
    }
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
    super::activities::put_away(state);
}

/// Puts a stream in the place of all that is on the canvas.
fn watch(state: &mut ShellState, name: StreamName) {
    if !is_shared(state, name) {
        return;
    }
    state.center = CenterView::Room;
    super::activities::stream_opened(state);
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
    super::activities::stream_opened(state);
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
