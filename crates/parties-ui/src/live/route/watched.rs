//! The streams the user watches: the commands about them, and what ends by
//! itself. Which of them are received is said in [`super::wishes`].
//!
//! A stream is named by who shares it and what it is: a member's screen and
//! their camera are two streams, and either can be watched, the user's own
//! too. A command about a stream that is not watched, or that ended while
//! the command was on its way, does nothing.
//!
//! A stream belongs to the room it was watched in: when the room, the
//! connection or the stream is gone, it is not watched any more
//! ([`watched_upkeep`]).

use parties_core::{ShareKind as VideoKind, VideoStream};

use super::super::effect::Effect;
use super::super::source::{PartyData, Sources};
use super::super::view::{Press, StreamOf, ViewState};
use super::video::video_kind;
use super::wishes::room_on_show;
use super::{activity_page, front, show_party, voice};
use crate::commands::Command;
use crate::model::{
    CanvasDrawn, CenterView, PartyId, StreamName, StreamView, UserId, View, WholeScreen,
};

/// Routes a command about a watched stream.
pub(super) fn route(view: &mut ViewState, sources: &Sources, command: Command) -> Vec<Effect> {
    if opens_a_stream(view, sources, &command) {
        view.pressed(Press::Stream);
        return Vec::new();
    }
    match command {
        Command::LeaveStream(name) => with(name, |stream| view.watched.leave(stream)),
        // The room shows its tiles again.
        Command::CloseStream => view.show_tiles(),
        Command::SetFullscreen(None) => view.leave_screen(),
        Command::SetFullscreen(Some(WholeScreen::Page(number))) => {
            activity_page::fills_screen(view, number);
        }
        Command::SetFullscreen(Some(WholeScreen::Stream(name))) => {
            let on_show = front(view, sources)
                .is_some_and(|(party, session)| room_on_show(view, party, &session.data));
            if let Some(stream) = stream_of(name).filter(|_| on_show) {
                view.fill_screen_with_stream(stream);
            }
        }
        Command::PopOutStream(name) => with(name, |stream| view.watched.pop_out(stream)),
        Command::ReturnStream(name) => with(name, |stream| {
            if view.watched.get(stream).is_some_and(|it| it.popped_out) {
                come_to_the_room(view, sources);
                view.watched.bring_back(stream);
            }
        }),
        Command::ReturnStreams => {
            if view.watched.iter().any(|it| it.popped_out) {
                come_to_the_room(view, sources);
                view.watched.bring_all_back();
            }
        }
        Command::SetStreamCameraShown(name, shown) => {
            with(name, |stream| view.watched.show_camera(stream, shown));
        }
        Command::MoveStreamCamera(name, corner) => {
            with(name, |stream| view.watched.move_camera(stream, corner));
        }
        Command::SetStreamDiagnostics(name, open) => {
            with(name, |stream| view.watched.show_diagnostics(stream, open));
        }
        Command::SetStreamMuted(name, muted) => {
            return sound(view, sources, name, |session, user| {
                Effect::SetStreamMuted {
                    session,
                    user,
                    muted,
                }
            });
        }
        Command::SetStreamVolume(name, percent) => {
            let percent = percent.clamp(0, StreamView::VOLUME_MAX);
            let now = voice(view, sources)
                .map(|(_, session)| sources.audio.stream(session.key, name.0.0).volume);
            if now.map(super::volume_percent) == Some(percent) {
                return Vec::new();
            }
            return sound(view, sources, name, |session, user| {
                Effect::SetStreamVolume {
                    session,
                    user,
                    volume: percent as f32 / 100.0,
                }
            });
        }
        _ => {}
    }
    Vec::new()
}

/// A stream as the engine names it; `None` for music, which is sound: there
/// is nothing of it to watch.
pub(in crate::live) fn stream_of((UserId(owner), source): StreamName) -> Option<StreamOf> {
    Some((owner, video_kind(source)?))
}

/// The window drew its canvas like this: what it has no room for is not received.
pub fn canvas_drawn(view: &mut ViewState, drawn: CanvasDrawn) {
    let cells = drawn.camera_cells.into_iter().filter_map(stream_of);
    view.watched.take_camera_cells(cells.collect());
    view.canvas_holds_both = drawn.holds_both;
}

fn with(name: StreamName, act: impl FnOnce(StreamOf)) {
    if let Some(stream) = stream_of(name) {
        act(stream);
    }
}

/// A stream comes back from its own window. On Home, on Settings and on another
/// party than that of its room there is no canvas for it to come to, and the
/// user would hear what no window shows: the room comes into view. That is the
/// way a press on the switcher goes, and a page of the settings of that party
/// that was left open under Home or Settings closes as it does on the way back
/// to a room (`Place::way`).
fn come_to_the_room(view: &mut ViewState, sources: &Sources) {
    view.pressed(Press::Stream);
    let Some((party, _)) = voice(view, sources) else {
        return;
    };
    if view.view != View::Party(PartyId(party)) {
        show_party(view, party);
        view.party_settings = None;
        view.center = CenterView::Room;
    }
}

/// Does `command` if it puts a stream that is there onto the canvas, and says whether
/// it did. Whether somebody pressed for that is the caller's to know.
pub(super) fn opens_a_stream(view: &mut ViewState, sources: &Sources, command: &Command) -> bool {
    let (name, is_alone) = match command {
        Command::WatchStream(owner, source) => ((*owner, *source), true),
        Command::AddStream(name) => (*name, false),
        _ => return false,
    };
    let Some(stream) = open(view, sources, name) else {
        return false;
    };
    if is_alone {
        view.watched.watch_only(stream);
    } else {
        view.watched.add(stream);
    }
    true
}

/// Brings the room into view for a stream that is shared into it. `None`,
/// and nothing has changed, for one that is not: it ended, or it is of
/// another room.
fn open(view: &mut ViewState, sources: &Sources, name: StreamName) -> Option<StreamOf> {
    let (_, session) = front(view, sources)?;
    let stream = stream_of(name)?;
    is_shared(&session.data, stream).then(|| {
        view.center = CenterView::Room;
        // The streams take the place of the tiles that card lay over.
        view.share_diagnostics = None;
        stream
    })
}

/// Whether this is a stream of the room the user is in.
pub(super) fn is_shared(data: &PartyData, (owner, kind): StreamOf) -> bool {
    data.in_room() && data.stream(owner, kind).is_some()
}

/// What `effect` makes of the sound of a watched stream, for this user
/// alone. Only one that has sound the user hears can be made louder or
/// muted: not a camera, and not the user's own share.
fn sound(
    view: &ViewState,
    sources: &Sources,
    name: StreamName,
    effect: impl FnOnce(super::super::source::SessionKey, u64) -> Effect,
) -> Vec<Effect> {
    let stream = stream_of(name).filter(|stream| view.watched.contains(*stream));
    let Some(((owner, kind), (_, session))) = stream.zip(voice(view, sources)) else {
        return Vec::new();
    };
    match session.data.stream(owner, kind).filter(|it| heard(it)) {
        Some(_) => vec![effect(session.key, owner)],
        None => Vec::new(),
    }
}

/// Whether a stream has sound the user hears: somebody else's, with a
/// track for its sound. The user's own share is not played back to them.
pub(in crate::live) const fn heard(stream: &VideoStream) -> bool {
    !stream.own && stream.audio_track.is_some()
}

/// The camera that goes with a watched stream: the camera of the member
/// whose screen it is, while that member shares both into the room. `None`
/// for every other stream: a camera that is watched has no second picture,
/// neither has a screen whose owner has no camera on, and a camera that is
/// watched itself is not drawn a second time.
pub(in crate::live) fn camera_of<'a>(
    view: &ViewState,
    data: &'a PartyData,
    (owner, kind): StreamOf,
) -> Option<&'a VideoStream> {
    let camera = (owner, VideoKind::Camera);
    if kind != VideoKind::Screen || view.watched.contains(camera) || !is_shared(data, (owner, kind))
    {
        return None;
    }
    data.stream(owner, VideoKind::Camera)
}

/// What ends by itself: a stream whose owner no longer shares it into the
/// room the user is in. A session that lost its connection is in no room:
/// after a reconnect it watches nothing until asked again. The whole screen
/// is given back when the room is no longer what the middle of the window
/// draws: the streams stay watched, in the window.
pub(super) fn watched_upkeep(view: &mut ViewState, sources: &Sources) {
    // The streams are of the room the user's voice is in.
    let voiced = voice(view, sources);
    let on_show = voiced.is_some_and(|(party, session)| room_on_show(view, party, &session.data));
    view.watched.retain(|watched| {
        voiced.is_some_and(|(_, session)| is_shared(&session.data, watched.shared()))
    });
    if !on_show {
        view.watched.leave_screen();
    }
}
