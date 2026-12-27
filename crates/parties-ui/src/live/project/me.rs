//! The user as the window shows them.

use super::super::route;
use super::super::source::Sources;
use super::super::view::ViewState;
use super::going;
use super::party::PartyView;
use crate::model::{Avatar, Presence, RoomRef, SelfState, UserId};

/// The user as the window shows them: the name, the picture and the
/// presence of the party in front (or of the profile), and the voice of
/// the party the user's voice is in ([`route::voice`]): its room, with the
/// name of the party when that is not the one in front, its latency, its
/// flags and its streams. And their camera, and where they are on the way to.
pub(super) fn me(
    sources: &Sources,
    view: &ViewState,
    front: Option<&PartyView>,
    voice: Option<&PartyView>,
) -> SelfState {
    let me = SelfState {
        own_camera: route::own_camera(view, sources),
        ..in_their_room(sources, front, voice)
    };
    going::heading_there(me, sources, view)
}

fn in_their_room(
    sources: &Sources,
    front: Option<&PartyView>,
    voice: Option<&PartyView>,
) -> SelfState {
    let mut me = front.map_or_else(|| nobody(sources), PartyView::me);
    let Some(voice) = voice.filter(|voice| Some(voice.party) != front.map(|front| front.party))
    else {
        return me;
    };
    let theirs = voice.me();
    me.voice_user = theirs.user;
    me.room = theirs.room.map(|room| RoomRef {
        party: Some(sources.party_name(voice.party)),
        ..room
    });
    me.latency_ms = theirs.latency_ms;
    me.muted = theirs.muted;
    me.deafened = theirs.deafened;
    me.server_muted = theirs.server_muted;
    me.server_deafened = theirs.server_deafened;
    me.streams = theirs.streams;
    me
}

/// The user while no party is in front: the name of the profile.
fn nobody(sources: &Sources) -> SelfState {
    let name = sources.client.settings.account.display_name.clone();
    let picture = sources.client.picture.as_ref();
    let avatar = Avatar::monogram(&name).with_picture(picture.map(|own| own.picture.clone()));
    SelfState {
        // What the user chose is what every party is told on connect.
        presence: if sources.client.settings.app.do_not_disturb {
            Presence::DoNotDisturb
        } else {
            Presence::Online
        },
        ..SelfState::new(UserId(0), name, avatar)
    }
}

#[cfg(test)]
mod tests {
    use parties_core::ShareKind;

    use super::super::super::SessionKey;
    use super::super::super::testing::{self, ME, NOW, in_lobby, party_data};
    use super::super::project;
    use super::*;

    #[test]
    fn the_camera_is_that_of_the_user_as_the_party_of_their_voice_knows_them() {
        let mut night = party_data("Night Shift");
        in_lobby(&mut night, vec![(ShareKind::Camera, 7)], Vec::new());
        let mut day = party_data("Day Shift");
        day.user_id = ME + 40;
        let mut sources = testing::sources(vec![
            (1, "Night Shift", Some(night)),
            (2, "Day Shift", Some(day)),
        ]);
        sources.microphone = Some(SessionKey(1));
        let mut view = ViewState::new(true, "Mila");
        for (front, user) in [(1, ME), (2, ME + 40)] {
            view.front = Some(front);
            let me = project(&sources, &view, NOW).me;
            assert!(me.streams.camera);
            assert_eq!((me.user, me.voice_user), (UserId(user), UserId(ME)));
        }
    }
}
