//! Watching a stream of the user's room, and sharing into it.

use super::{
    super::{Pictures, camera_menu, music::music_menu, share_picker},
    close_menus,
};
use crate::model::{
    CameraInset, CenterView, Corner, ShareKind, ShellState, StreamSource, StreamView, UserId,
};

/// Whether `owner` shares `source` into the room the user is in: a stream
/// stays there.
pub(super) fn is_shared(state: &ShellState, owner: UserId, source: StreamSource) -> bool {
    state.me.room.as_ref().is_some_and(|own| {
        state
            .voice_rooms
            .iter()
            .filter(|room| room.id == own.id)
            .flat_map(|room| &room.streams)
            .any(|stream| stream.owner == owner && stream.source == source)
    })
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

/// Puts a stream on show in place of the tiles of the room. The small
/// picture of a camera rests in `camera_corner`.
pub(super) fn watch(
    state: &mut ShellState,
    owner: UserId,
    source: StreamSource,
    camera_corner: Corner,
) {
    if !is_shared(state, owner, source) {
        return;
    }
    // The camera of who shares the screen is a small picture on it.
    let camera = (source == StreamSource::Screen && is_shared(state, owner, StreamSource::Camera))
        .then_some(CameraInset {
            hidden: false,
            corner: camera_corner,
        });
    state.center = CenterView::Room;
    // Another stream comes on show as the one before was: in the window,
    // on the whole screen, or in the window of its own.
    let (fullscreen, popped_out) = state
        .stream_view
        .as_ref()
        .map_or((false, false), |view| (view.fullscreen, view.popped_out));
    state.stream_view = Some(StreamView {
        owner,
        source,
        volume: 100,
        has_sound: true,
        muted: false,
        diagnostics_open: false,
        fullscreen,
        problem: String::new(),
        camera,
        popped_out,
        stats: super::super::stream_stats(),
    });
}
