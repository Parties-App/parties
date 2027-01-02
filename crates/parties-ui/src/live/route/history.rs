//! Going back and forward: which places the window was on, and the way back
//! to one, by the rule of `model::history`.

use parties_proto::v2::ChannelKind;

use super::super::effect::Effect;
use super::super::project::{selected_channel, stream_source};
use super::super::source::{SessionSource, Sources};
use super::super::view::{ViewState, WatchedStream};
use super::route;
use super::watched::{is_shared, opens_a_stream, stream_of};
use crate::model::{
    CanvasPlace, ChannelId, Direction, PartyPlace, Place, ShellState, StreamName, UserId,
};

/// Notes the place `state`, what the window shows after a turn, is.
pub fn note_place(view: &mut ViewState, sources: &Sources, state: &ShellState) {
    if let Some(place) = Place::of(state) {
        let mut history = core::mem::take(&mut view.history);
        history.arrive(place, |place| is_there(view, sources, place));
        view.history = history;
    }
}

/// Goes back or forward: the commands of the way to the next place that is
/// still there, each as if the user had sent it. The streams of it are the one
/// exception: nobody pressed them, so they come back behind what was opened last
/// and take no start back.
///
/// A page on the whole screen is over every place and is in none of them. Either press
/// gives the window back then and leads no further.
pub(super) fn travel(
    view: &mut ViewState,
    sources: &Sources,
    direction: Direction,
    now_ms: i64,
) -> Vec<Effect> {
    // Nothing leads out of the first run but its own steps.
    if view.onboarding.is_some() {
        return Vec::new();
    }
    if view.page_fills_screen() {
        view.leave_screen();
        return Vec::new();
    }
    let mut history = core::mem::take(&mut view.history);
    let next = history.step(direction, |place| left_of(view, sources, place));
    view.history = history;
    let Some(place) = next else {
        return Vec::new();
    };
    let selected = match place {
        Place::Party(party, _) => sources
            .session_of(party.0)
            .map(|session| open_channel(view, sources, party.0, session)),
        Place::Home | Place::Settings(_) => None,
    };
    let now = canvas(view);
    if place.is_another_canvas(now) {
        view.watched.begin_canvas();
    }
    (place.way(selected, now).into_iter())
        .flat_map(|command| {
            if opens_a_stream(view, sources, &command) {
                return Vec::new();
            }
            route(view, sources, command, now_ms)
        })
        .collect()
}

/// The channel `party` has open, by the name the projection gives it: 0 in
/// a party without one.
fn open_channel(
    view: &ViewState,
    sources: &Sources,
    party: u64,
    session: &SessionSource,
) -> ChannelId {
    ChannelId(selected_channel(sources, view, party, &session.data).unwrap_or(0))
}

/// The canvas the user has now, whether or not the room is in view.
fn canvas(view: &ViewState) -> Option<CanvasPlace> {
    CanvasPlace::new(view.watched.canvas(), view.watched.on_canvas().map(name))
}

fn name(watched: &WatchedStream) -> StreamName {
    (UserId(watched.owner), stream_source(watched.kind))
}

/// What there still is of `place`: a canvas without the streams that ended;
/// any other place as it was, or nothing.
fn left_of(view: &ViewState, sources: &Sources, place: Place) -> Option<Place> {
    let Place::Party(party, PartyPlace::Canvas(streams)) = place else {
        return is_there(view, sources, place).then_some(place);
    };
    let data = &sources.session_of(party.0)?.data;
    let apart = view.watched.iter().filter(|watched| watched.popped_out);
    let apart: Vec<StreamName> = apart.map(name).collect();
    let left = streams.left(canvas(view), &apart, |name| {
        stream_of(name).is_some_and(|stream| is_shared(data, stream))
    });
    left.map(|left| Place::Party(party, PartyPlace::Canvas(left)))
}

/// Whether the window can still be brought to `place` without anything
/// being joined, connected or shared for it.
fn is_there(view: &ViewState, sources: &Sources, place: Place) -> bool {
    let Place::Party(party, part) = place else {
        return true;
    };
    let Some(session) = sources
        .party(party.0)
        .and_then(|record| sources.session_of(record.id))
    else {
        return false;
    };
    let data = &session.data;
    match part {
        PartyPlace::Chat(channel) => {
            data.channel(channel.0, ChannelKind::Text).is_some()
                || channel == open_channel(view, sources, party.0, session)
        }
        PartyPlace::Room(room) => data.own_room() == Some(room.0),
        PartyPlace::Canvas(_) => left_of(view, sources, place).is_some(),
        PartyPlace::Settings(page) => data.settings_pages().contains(&page),
    }
}
