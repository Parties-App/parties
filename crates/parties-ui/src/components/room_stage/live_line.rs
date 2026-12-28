//! How many streams are live, for the header of the room.

use super::GRID_FROM;
use crate::{
    model::{StreamSource, VoiceRoom},
    msg,
};

/// "2 screens and 2 cameras live": what the header says while the stage
/// shows streams. `None` below that.
pub(super) fn live_line(room: &VoiceRoom) -> Option<String> {
    if room.streams.len() < GRID_FROM {
        return None;
    }
    let count = |source: StreamSource, said: fn(usize) -> String| {
        let count = room
            .streams
            .iter()
            .filter(|stream| stream.source == source)
            .count();
        (count > 0).then(|| said(count))
    };
    let parts: Vec<String> = [
        count(StreamSource::Screen, msg::room_live_screens),
        count(StreamSource::Camera, msg::room_live_cameras),
        count(StreamSource::Music, msg::room_live_music),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| msg::room_live(&crate::l10n::list(&parts)))
}
