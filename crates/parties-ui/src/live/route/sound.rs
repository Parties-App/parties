//! How the user hears a voice room on a phone: the menu of the ways there are,
//! the choice, and what a stream they opened does to it. The rule itself is
//! the engine's
//! ([`AudioControl::hear_the_room_on`](parties_core::AudioControl::hear_the_room_on)).

use parties_core::ConnectionState;

use super::super::effect::{Effect, RoomSound};
use super::super::project::sound_ways;
use super::super::source::Sources;
use super::super::view::{SessionStream, ViewState};
use super::voice;
use crate::model::VoiceBlockMenu;

/// Opens the menu, where there is a room to hear and more than one way.
pub(super) fn open_menu(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    let session = voice(view, sources).map(|(_, session)| &session.data);
    let is_held = session.is_some_and(|data| data.own().server_deafened);
    let has_room =
        view.room_presses.ahead().is_some() || session.is_some_and(|data| data.in_room());
    // As the system has them, and not as the menu showed them last.
    view.sound.menu_opens(&[]);
    let ways = sound_ways(sources, view);
    if is_held || !has_room || ways.len() < 2 {
        return Vec::new();
    }
    view.close_menus();
    view.sound.menu_opens(&ways);
    view.open_menu = Some(VoiceBlockMenu::Sound);
    vec![Effect::RefreshDevices]
}

/// Hears the room on a device of the list.
pub(super) fn hear_on(view: &ViewState, sources: &Sources, device: String) -> Vec<Effect> {
    let mut ways = sound_ways(sources, view).into_iter();
    let is_listed = ways.any(|way| way.device == device);
    let hears = is_listed.then_some(Effect::RoomSound(RoomSound::On(device)));
    hears.into_iter().collect()
}

/// The user is in another room, or in none: the menu was about the one they
/// were in.
pub(super) fn close_menu(view: &mut ViewState) {
    if view.open_menu == Some(VoiceBlockMenu::Sound) {
        view.open_menu = None;
    }
}

/// Tells the engine of a stream the user opened or left since the last turn.
/// A turn asks once the watched streams are settled ([`super::stream_upkeep`]).
///
/// The stream is the one a phone shows: the first of the canvas, as in
/// [`ShellModel::stream_of_phone`](crate::view_model::ShellModel::stream_of_phone),
/// and there is never a second one there. On a computer the first of several
/// says little about what the user did, and does not have to: the engine moves
/// the sound only from the ear to the loudspeaker, and a computer has no device
/// that is either.
pub fn watching_upkeep(view: &mut ViewState, sources: &Sources) -> Option<Effect> {
    let mut on_canvas = view.watched.on_canvas();
    let now = on_canvas.next().and_then(|shown| {
        let (_, session) = voice(view, sources)?;
        let stream = session.data.stream(shown.owner, shown.kind)?;
        // Nobody watches their own.
        (!stream.own).then_some(SessionStream {
            session: session.key,
            owner: shown.owner,
            kind: shown.kind,
        })
    });
    let comes_back = |key| {
        let mut sessions = sources.sessions.iter();
        sessions.any(|session| {
            session.key == key
                && matches!(
                    session.data.connection,
                    ConnectionState::Reconnecting { .. }
                )
        })
    };
    let told = view.sound.followed.follow(now, comes_back);
    told.map(Effect::RoomSound)
}

#[cfg(test)]
mod tests;
