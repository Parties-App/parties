//! The voice rooms of the party the fixtures show, with who is in them and
//! what is shared there.

use super::{ROOM_GENERAL, ROOM_LATE_NIGHT, ROOM_QUIET_FOCUS};
use crate::model::{
    Avatar, Picture, RoomActivity, RoomMember, RoomStream, StreamSource, UserId, VoiceRoom,
};

/// The rooms, with `preview` as the still of the one stream.
pub(super) fn voice_rooms(
    preview: Option<Picture>,
    [tuxick, ice_troll, ivan, sara, maks, maya, liam]: [&Avatar; 7],
) -> Vec<VoiceRoom> {
    let room_member = |id: u64, name: &str, avatar: &Avatar, activity| RoomMember {
        user: UserId(id),
        name: name.to_owned(),
        avatar: avatar.clone(),
        activity,
    };
    vec![
        VoiceRoom {
            id: ROOM_GENERAL,
            name: "General".to_owned(),
            topic: "Hang out, no agenda. Streams welcome.".to_owned(),
            streams: vec![RoomStream {
                owner: UserId(4),
                source: StreamSource::Screen,
                quality: "1440p, 60 fps, AV1".to_owned(),
                watching: Some(3),
                note: String::new(),
                sound: false,
                preview,
                preview_before: None,
            }],
            members: vec![
                room_member(1, "tuxick", tuxick, RoomActivity::Listening),
                room_member(2, "IceTroll", ice_troll, RoomActivity::Speaking),
                room_member(4, "ivan", ivan, RoomActivity::SharingScreen),
                room_member(3, "Sara", sara, RoomActivity::Listening),
                room_member(5, "Maks", maks, RoomActivity::Muted),
            ],
        },
        VoiceRoom {
            id: ROOM_LATE_NIGHT,
            name: "Late night".to_owned(),
            topic: "For the ones who are still up.".to_owned(),
            streams: Vec::new(),
            members: vec![
                room_member(6, "Maya", maya, RoomActivity::Listening),
                room_member(7, "Liam", liam, RoomActivity::Deafened),
            ],
        },
        VoiceRoom {
            id: ROOM_QUIET_FOCUS,
            name: "Quiet focus".to_owned(),
            topic: "Microphones off, heads down.".to_owned(),
            streams: Vec::new(),
            members: Vec::new(),
        },
    ]
}
