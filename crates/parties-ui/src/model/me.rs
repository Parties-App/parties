//! The user as the window shows them: their name and picture, the voice
//! room they are in, and what holds their microphone or their sound off.

use super::{Avatar, OwnCamera, PartyId, Presence, RoomId, SoundWay, Streams, UserId, VoiceRoom};
use crate::msg;

#[derive(Clone, Debug, PartialEq)]
pub struct SelfState {
    pub user: UserId,
    /// Who they are in the party of their voice, which is not always the one in
    /// front: that party knows their streams by it.
    pub voice_user: UserId,
    pub name: String,
    pub avatar: Avatar,
    pub presence: Presence,
    /// The voice room the user is in: in the party in front, or in
    /// another one ([`RoomRef::party`]). The voice block, mute, deafen,
    /// "Leave" and the Stream menu act on it.
    pub room: Option<RoomRef>,
    /// The voice room the user asked for, here or in another party, and is not
    /// let into yet: "Leave" ends that too. They are in [`Self::room`] until
    /// then, and it is never that one.
    pub going_into: Option<GoingInto>,
    /// The latency, the flags and the streams of the user's voice: of the
    /// party of [`Self::room`], or of the party in front outside a room.
    pub latency_ms: Option<u32>,
    pub muted: bool,
    pub deafened: bool,
    /// A moderator muted the user: they cannot unmute themselves.
    pub server_muted: bool,
    /// A moderator deafened the user: they cannot undeafen themselves.
    pub server_deafened: bool,
    pub streams: Streams,
    /// The camera of a phone, before it is sent and while it is.
    pub own_camera: OwnCamera,
    /// The ways the user can be reached by the sound of a voice room, where
    /// the system says what they are: on a phone. The phone's own come first.
    pub sound_ways: Vec<SoundWay>,
}

impl SelfState {
    /// Somebody who is online and in no voice room, with nothing off.
    pub fn new(user: UserId, name: impl Into<String>, avatar: Avatar) -> Self {
        Self {
            user,
            voice_user: user,
            name: name.into(),
            avatar,
            presence: Presence::Online,
            room: None,
            going_into: None,
            latency_ms: None,
            muted: false,
            deafened: false,
            server_muted: false,
            server_deafened: false,
            streams: Streams::default(),
            own_camera: OwnCamera::default(),
            sound_ways: Vec::new(),
        }
    }

    /// Whether there is a voice room to leave: one the user is in, or one
    /// they are on the way into.
    pub const fn can_leave(&self) -> bool {
        self.room.is_some() || self.going_into.is_some()
    }

    /// The voice room the user is on the way into, where it can be said.
    pub fn room_ahead(&self) -> Option<&RoomRef> {
        self.going_into.as_ref().and_then(GoingInto::room)
    }

    /// The voice room the user is in, when it is a room of the party in
    /// front: the one its room list marks and its middle shows.
    pub fn room_here(&self) -> Option<&RoomRef> {
        self.room.as_ref().filter(|room| room.party.is_none())
    }

    /// The voice room the user is in, whichever party is in front: one of the
    /// `rooms` of that, or the one `elsewhere`. The watched streams are of this
    /// room, and [`Self::voice_user`] is who the user is in it.
    pub fn room_of_voice<'a>(
        &self,
        rooms: &'a [VoiceRoom],
        elsewhere: Option<&'a VoiceRoom>,
    ) -> Option<&'a VoiceRoom> {
        match self.room_here() {
            Some(own) => rooms.iter().find(|room| room.id == own.id),
            None => elsewhere,
        }
    }

    /// The way the sound goes now, where that is known.
    pub fn sound_way_used(&self) -> Option<&SoundWay> {
        self.sound_ways.iter().find(|way| way.used)
    }

    /// Whether there is a way to choose for the sound of the voice room the
    /// user is in, or on the way into.
    pub const fn can_choose_sound_way(&self) -> bool {
        self.can_leave() && self.sound_ways.len() > 1
    }

    /// Whether nobody hears the user in the room they are in, and they did not
    /// choose that, nor a moderator.
    pub fn is_unheard(&self) -> bool {
        self.means_to_be_heard() && self.room.as_ref().is_some_and(|room| room.unheard)
    }

    /// Whether the user is in a room and neither they nor a moderator turned
    /// their microphone off.
    pub fn means_to_be_heard(&self) -> bool {
        let silent = self.muted || self.deafened || self.held_by_moderator().is_some();
        !silent && self.room.is_some()
    }

    /// What the voice block says under the user's name: the room they
    /// are in, with its party when that is not the party in front, or
    /// their presence. A user nobody hears ([`Self::is_unheard`]) reads that
    /// instead: nothing else in the window looks wrong then.
    pub fn place(&self) -> String {
        match &self.room {
            Some(_) if self.is_unheard() => msg::voice_unheard().to_owned(),
            Some(RoomRef {
                name,
                party: Some(party),
                ..
            }) => msg::voice_in_room_of_party(name, party),
            Some(room) => msg::voice_in_room(&room.name),
            None => self.presence.label().to_owned(),
        }
    }

    /// The line under the call controls while a moderator holds the
    /// microphone or the sound off.
    pub fn held_by_moderator(&self) -> Option<&'static str> {
        match (self.server_muted, self.server_deafened) {
            (true, true) => Some(msg::voice_held_both()),
            (true, false) => Some(msg::voice_held_mute()),
            (false, true) => Some(msg::voice_held_deafen()),
            (false, false) => None,
        }
    }
}

/// A voice room by where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomRef {
    pub id: RoomId,
    pub name: String,
    /// The party the room is in, whether it is in front or not.
    pub party_id: PartyId,
    /// The name of that party, when it is not the party in front.
    pub party: Option<String>,
    /// The server has no track of the user's microphone there, for longer
    /// than a join takes: nobody hears them. The engine goes on asking.
    pub unheard: bool,
}

impl RoomRef {
    /// A room of the party in front, where the user is heard.
    pub fn here(id: RoomId, name: impl Into<String>, party_id: PartyId) -> Self {
        Self {
            id,
            name: name.into(),
            party_id,
            party: None,
            unheard: false,
        }
    }
}

/// Where a user who asked for a voice room is on the way to.
#[derive(Clone, Debug, PartialEq)]
pub enum GoingInto {
    Room(RoomRef),
    /// Into a room nobody can name: its party does not list it any more.
    Unknown,
}

impl GoingInto {
    pub const fn room(&self) -> Option<&RoomRef> {
        match self {
            Self::Room(room) => Some(room),
            Self::Unknown => None,
        }
    }
}

/// The menus of the user's own controls, of which one is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceBlockMenu {
    /// It opens upwards from the voice block, and so does the next.
    Stream,
    Presence,
    /// Where a phone is heard ([`SelfState::sound_ways`]).
    Sound,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Pictures};

    #[test]
    fn a_user_nobody_hears_reads_it_unless_they_are_silent_anyway() {
        let mut me = fixtures::glass_shell(&Pictures::none()).me;
        (me.muted, me.deafened) = (false, false);
        (me.server_muted, me.server_deafened) = (false, false);
        assert_eq!(me.place(), "In General");
        if let Some(room) = &mut me.room {
            room.unheard = true;
        }
        assert_eq!(me.place(), msg::voice_unheard());
        for silent in [
            |me: &mut SelfState| me.muted = true,
            |me: &mut SelfState| me.deafened = true,
            |me: &mut SelfState| me.server_muted = true,
        ] {
            let mut me = me.clone();
            silent(&mut me);
            assert_eq!(me.place(), "In General");
        }
    }
}
