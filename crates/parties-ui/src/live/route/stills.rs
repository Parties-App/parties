//! Which streams the window draws the still of: the preview picture the
//! client of its owner sends when the stream starts and once a minute after
//! that. The engine fetches the still of a stream only when it is asked to,
//! so the window names the streams whose stills it draws ([`wanted_stills`])
//! and no others.
//!
//! Two places have them, and never both at once:
//!
//! - *the tiles of the room*, while nothing is watched: of every stream of
//!   others nobody opened. A stream the window watches has a live picture
//!   there;
//! - *the strip* under the watched streams and the page of an activity, where the
//!   room has enough streams for tiles ([`strip_tiles_from`]): of every stream of
//!   others, the one that is watched too. No stream is watched for the strip.
//!
//! The stills of the user's own streams are made here and not fetched: the
//! engine has them.

use parties_core::WatchState;

use super::super::effect::StreamKey;
use super::super::limits::MAX_SHOWN_STILLS;
use super::super::source::Sources;
use super::super::view::ViewState;
use super::front;
use super::wishes::room_in_view;
use crate::model::strip_tiles_from;

/// The streams whose still the window draws right now, at most
/// [`MAX_SHOWN_STILLS`]. None while nobody can see them: on another view, in
/// a window that is not on the screen, and under a stream that fills it.
///
/// The window knows a stream by who shares it and what it is; of two
/// sessions of a member that share the same kind the first by track has the
/// tile.
pub fn wanted_stills(view: &ViewState, sources: &Sources) -> Vec<StreamKey> {
    let Some((party, session)) = front(view, sources) else {
        return Vec::new();
    };
    let data = &session.data;
    if !room_in_view(view, party, data) {
        return Vec::new();
    }
    let mut tiles: Vec<&parties_core::VideoStream> = Vec::new();
    for stream in data.room_streams() {
        let same = |tile: &&parties_core::VideoStream| {
            (tile.user_id, tile.kind) == (stream.user_id, stream.kind)
        };
        if !tiles.iter().any(same) {
            tiles.push(stream);
        }
    }
    let page = view.activities.pages.open();
    let has_page = page.is_some_and(|page| page.in_front);
    let in_the_strip = has_page || !view.watched.is_empty();
    let covered = view.watched.full_screen().is_some();
    if covered || (in_the_strip && tiles.len() < strip_tiles_from(has_page)) {
        return Vec::new();
    }
    tiles
        .into_iter()
        .filter(|tile| !tile.own && (in_the_strip || tile.watch == WatchState::NotWatching))
        .take(MAX_SHOWN_STILLS)
        .map(|tile| StreamKey {
            session: session.key,
            track: tile.track_id,
        })
        .collect()
}
