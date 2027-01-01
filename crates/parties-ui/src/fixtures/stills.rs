//! The preview pictures of streams nobody opened yet.

use super::{Pictures, ROOM_GENERAL, glass_room, picture_size};
use crate::model::{Picture, RoomStream, ShellState, StreamSource, UserId};

/// The stills of [`glass_stream_previews`], with the size of each: a
/// screen, a screen twice as wide, and a phone held upright. They are
/// always there, pictures folder or not: a frame along the edges, which
/// a cut side takes along, and a circle in the middle, which stays one
/// only while nothing is squeezed.
pub fn stream_stills() -> [(Picture, (u32, u32)); 3] {
    let still = |bytes: &'static [u8]| {
        let picture = Picture::from_bytes(bytes);
        let size = picture_size(&picture);
        (picture, size)
    };
    [
        still(include_bytes!("still-16x9.png").as_slice()),
        still(include_bytes!("still-32x9.png").as_slice()),
        still(include_bytes!("still-9x16.png").as_slice()),
    ]
}

/// The room with three streams nobody opened yet, each with the preview
/// picture its owner sent: ivan's screen in 16:9, Sara's twice as wide
/// (32:9) and the camera of IceTroll's phone, held upright (9:16). Every
/// tile is filled by its picture; of the wide one the sides are cut off,
/// of the high one the top and the bottom.
pub fn glass_stream_previews(pictures: &Pictures) -> ShellState {
    let mut state = glass_room(pictures);
    let [screen, wide, upright] = stream_stills();
    let stream =
        |owner: u64, source, quality: &str, (preview, _): (Picture, (u32, u32))| RoomStream {
            owner: UserId(owner),
            source,
            quality: quality.to_owned(),
            watching: None,
            note: String::new(),
            sound: false,
            preview: Some(preview),
            preview_before: None,
        };
    if let Some(room) = state
        .voice_rooms
        .iter_mut()
        .find(|room| room.id == ROOM_GENERAL)
    {
        room.streams = vec![
            stream(4, StreamSource::Screen, "1440p, 60 fps, AV1", screen),
            stream(3, StreamSource::Screen, "1080p, 30 fps, AV1", wide),
            stream(2, StreamSource::Camera, "720p, 30 fps", upright),
        ];
    }
    state
}
