//! What the window asks of the engine for the streams the user watches, and
//! which of them it draws.
//!
//! A stream is watched for as long as the user has it open, whatever the
//! window draws: its sound goes on while they read a text channel or have
//! the window in the tray. Its pictures are received and decoded only while
//! they are drawn somewhere somebody can see them. Like the chat that is
//! open, this is a wish the driver follows, not an effect in the queue: the
//! latest wish wins ([`stream_wishes`]).
//!
//! | Where the stream is | Pictures |
//! |---|---|
//! | On the canvas | While the room is in view, the canvas has room for it beside a page, and nothing else has the whole screen |
//! | On the whole screen | While the room is in view |
//! | In a window of its own | Always: that window is on the screen for as long as it is open |
//! | The camera in the corner of its owner's screen | While its small picture is drawn |
//!
//! The room is in view while it is what the middle of the window draws, in a
//! window that is on the screen: not while the user reads a text channel,
//! has the settings of the party open, is on Home or in Settings, while the
//! first run covers the window, or while the window is in the tray or
//! minimised. A window that is merely behind another one is on the screen.
//! When the room comes back into view the pictures are asked for again, and
//! start with a keyframe.
//!
//! The camera of a member whose screen is watched is a stream of its own to
//! the engine, watched only while its small picture is drawn: not while the
//! user put it away, not in a cell that is too small for it, not while that
//! camera is watched itself. It has no sound, so giving it back costs
//! nothing but its picture.
//!
//! The user's own streams are never asked for: their pictures are what was
//! captured.
//!
//! How large a stream is drawn is not said to the engine: every viewer gets
//! the stream its owner sends, at the size and the bitrate it is sent with.

use parties_core::{SharePhase, VideoStream, WatchState};

use super::super::effect::{ShownStream, StreamKey};
use super::super::limits::MAX_SHOWN_STREAMS;
use super::super::source::{PartyData, SessionSource, Sources};
use super::super::view::{ViewState, WatchedStream};
use super::watched::camera_of;
use super::{front, phone_camera, voice};
use crate::model::{SettingsPage, View};

/// What the window wants of the engine for one stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamWish {
    /// The stream to watch.
    pub stream: StreamKey,
    /// Whether its pictures are wanted: somebody can see them.
    pub pictures: bool,
    /// The user opened it, and is told when it cannot be watched. The camera
    /// in the corner of a screen came along by itself, and leaves quietly.
    pub opened: bool,
}

/// The streams of others the window wants watched, each once: the ones the
/// user opened in their order, then the cameras in their corners. At most
/// [`MAX_SHOWN_STREAMS`].
pub fn stream_wishes(view: &ViewState, sources: &Sources) -> Vec<StreamWish> {
    let Some((party, session)) = voice(view, sources) else {
        return Vec::new();
    };
    let opened = in_room(view, session).map(|(watched, stream)| {
        let pictures = is_in_view(view, party, &session.data, watched);
        (stream, pictures, true)
    });
    let cameras = cameras_in_view(view, party, session).map(|camera| (camera, true, false));
    opened
        .chain(cameras)
        .filter(|(stream, ..)| !stream.own)
        .map(|(stream, pictures, opened)| StreamWish {
            stream: key(session, stream),
            pictures,
            opened,
        })
        .take(MAX_SHOWN_STREAMS)
        .collect()
}

/// The watched stream the engine names `stream`: `None` for the camera in
/// the corner of a screen, which nobody opened.
pub(super) fn opened_as<'a>(
    view: &'a ViewState,
    sources: &'a Sources,
    stream: StreamKey,
) -> Option<&'a WatchedStream> {
    let (_, session) = voice(view, sources)?;
    in_room(view, session)
        .find(|(_, of_room)| key(session, of_room) == stream)
        .map(|(watched, _)| watched)
}

const fn key(session: &SessionSource, stream: &VideoStream) -> StreamKey {
    StreamKey {
        session: session.key,
        track: stream.track_id,
    }
}

/// The watched streams with what they are in the user's room.
fn in_room<'a>(
    view: &'a ViewState,
    session: &'a SessionSource,
) -> impl Iterator<Item = (&'a WatchedStream, &'a VideoStream)> {
    let data = &session.data;
    let watched = view.watched.iter().filter(|_| data.in_room());
    watched.filter_map(|watched| Some((watched, data.stream(watched.owner, watched.kind)?)))
}

/// Whether somebody can see the pictures of a watched stream.
fn is_in_view(view: &ViewState, party: u64, data: &PartyData, watched: &WatchedStream) -> bool {
    let is_covered = view.is_under_the_screen(watched.shared());
    let has_room = !is_covered && view.on_canvas().pictures;
    watched.popped_out || (has_room && room_in_view(view, party, data))
}

/// The cameras that are drawn in the corners of the screens of their owners:
/// there is one, the user did not put it away, and the stream is in the main
/// window with room for it. The window of a stream that was popped out shows
/// that stream alone.
fn cameras_in_view<'a>(
    view: &'a ViewState,
    party: u64,
    session: &'a SessionSource,
) -> impl Iterator<Item = &'a VideoStream> {
    let data = &session.data;
    in_room(view, session)
        .map(|(watched, _)| watched)
        .filter(|watched| !watched.popped_out && !watched.camera_hidden)
        .filter(move |watched| is_in_view(view, party, data, watched))
        .filter(|watched| view.watched.has_camera_room(watched.shared()))
        .filter_map(|watched| camera_of(view, data, watched.shared()))
}

/// The streams the window draws pictures of right now, at most
/// [`MAX_SHOWN_STREAMS`]: the watched ones somebody can see, with the
/// cameras in their corners; or, while nothing is watched, the user's own
/// shares on their tiles. A picture nobody sees is not copied. And on top, on
/// a phone, the user's own camera, wherever they are.
pub fn shown_streams(view: &ViewState, sources: &Sources) -> Vec<ShownStream> {
    let mut shown = streams_in_room(view, sources);
    if let Some(own) = phone_camera::shown(view, sources)
        && !shown.contains(&own)
    {
        shown.push(own);
    }
    shown
}

/// What of [`shown_streams`] the room draws.
fn streams_in_room(view: &ViewState, sources: &Sources) -> Vec<ShownStream> {
    if view.watched.is_empty() {
        return shares_on_tiles(view, sources);
    }
    let Some((party, session)) = voice(view, sources) else {
        return Vec::new();
    };
    let shown = |stream: &VideoStream| ShownStream {
        stream: key(session, stream),
        owner: stream.user_id,
        kind: stream.kind,
        own: stream.own,
    };
    in_room(view, session)
        .filter(|(watched, _)| is_in_view(view, party, &session.data, watched))
        .map(|(_, stream)| stream)
        .chain(cameras_in_view(view, party, session))
        // A stream of another member has pictures once it is asked for; the
        // user's own once it is live, as it was captured.
        .filter(|stream| stream.own || stream.watch != WatchState::NotWatching)
        .map(shown)
        .take(MAX_SHOWN_STREAMS)
        .collect()
}

/// The user's own shares, on the tiles of the room.
fn shares_on_tiles(view: &ViewState, sources: &Sources) -> Vec<ShownStream> {
    let Some((party, session)) = front(view, sources) else {
        return Vec::new();
    };
    let data = &session.data;
    if !room_in_view(view, party, data) || view.has_full_screen() {
        return Vec::new();
    }
    let live = data
        .shares
        .values()
        .filter(|share| share.phase == SharePhase::Live);
    live.filter_map(|share| {
        Some(ShownStream {
            stream: StreamKey {
                session: session.key,
                track: share.track_id?,
            },
            owner: data.user_id,
            kind: share.kind,
            own: true,
        })
    })
    .take(MAX_SHOWN_STREAMS)
    .collect()
}

/// Whether the room is what the middle of the window draws, whether or
/// not the window itself can be seen.
pub(super) fn room_on_show(view: &ViewState, party: u64, data: &PartyData) -> bool {
    view.looks_at_the_room_of(party) && data.in_room()
}

/// Whether somebody can see the room: it is what the middle of the window
/// draws, and the window is on the screen.
pub(super) fn room_in_view(view: &ViewState, party: u64, data: &PartyData) -> bool {
    view.shown && room_on_show(view, party, data)
}

/// Whether the window is to fill the screen with a stream or the page of an
/// activity. The shell follows it
/// ([`LiveOptions::full_screen`](super::super::LiveOptions::full_screen)).
/// A window that was minimised keeps the wish: it comes back as it was. A stream
/// is over with its connection; a page waits for it where it is.
pub fn full_screen(view: &ViewState, sources: &Sources) -> bool {
    let has_stream = || {
        view.watched.full_screen().is_some()
            && front(view, sources)
                .is_some_and(|(party, session)| room_on_show(view, party, &session.data))
    };
    view.page_fills_screen() || has_stream()
}

/// Whether the statistics of the video are on show outside the
/// diagnostics: the Video and sharing page names the encoder of a share
/// that runs. The engine publishes them twice a second; the window takes
/// a turn for them only then. The diagnostics have a clock of their own:
/// a sample a second while a card or the overlay is on show
/// ([`diagnostics_in_view`]).
pub fn stats_in_view(view: &ViewState, sources: &Sources) -> bool {
    view.onboarding.is_none()
        && view.view == View::Settings
        && view.settings_page == SettingsPage::VideoAndSharing
        && sources
            .sessions
            .iter()
            .any(|session| !session.data.shares.is_empty())
}

/// Which of the diagnostics are on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiagnosticsWish {
    /// The cards of watched streams ([`WatchedStreams::has_card_in_view`](super::super::view::WatchedStreams::has_card_in_view)).
    pub streams: bool,
    /// The card of a share of the user, over the tiles of the room.
    pub share: bool,
    /// The overlay.
    pub overlay: bool,
}

impl DiagnosticsWish {
    /// Whether anything of the diagnostics is on show.
    pub const fn any(self) -> bool {
        self.streams || self.share || self.overlay
    }
}

/// Which of the diagnostics are on show: the driver samples the engine
/// for them once a second while any is, and not at all otherwise.
///
/// A card is on show while it is open and its room is what the middle of
/// the window draws. The overlay is on show while "Show overlay" of the
/// App page is on, on every view. Nothing is on show during the first
/// run, or in a window that is in the tray or minimised: nobody reads a
/// number there.
pub fn diagnostics_in_view(view: &ViewState, sources: &Sources) -> DiagnosticsWish {
    if view.onboarding.is_some() || !view.shown {
        return DiagnosticsWish::default();
    }
    let room = front(view, sources)
        .is_some_and(|(party, session)| room_in_view(view, party, &session.data));
    let mut watched = view.watched.iter();
    DiagnosticsWish {
        streams: room
            && view.on_canvas().pictures
            && !view.page_fills_screen()
            && watched.any(|stream| view.watched.has_card_in_view(stream)),
        share: room && view.watched.is_empty() && view.share_diagnostics.is_some(),
        overlay: sources.client.settings.app.diagnostics_overlay,
    }
}
