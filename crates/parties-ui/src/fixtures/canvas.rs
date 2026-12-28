//! Fixture data of the canvas: a room with as many streams as are asked
//! for, all of them watched.

use lurq::images::ImageData;

use super::{Pictures, glass_strip, stream_stats};
use crate::{
    model::{ShellState, StreamSource, StreamView, UserId},
    view_model::StreamSurface,
};

/// Pictures in the proportions people share: a screen, an ultrawide one, a
/// phone held upright, a camera of 4 by 3, a screen of 16 by 10.
pub const MIXED: [(u32, u32); 5] = [(320, 180), (344, 144), (90, 195), (240, 180), (320, 200)];

/// A stream as it is when the user begins to watch it.
pub(super) fn watched_stream(owner: UserId, source: StreamSource) -> StreamView {
    StreamView {
        owner,
        source,
        volume: 100,
        has_sound: true,
        muted: false,
        diagnostics_open: false,
        problem: String::new(),
        camera: None,
        popped_out: false,
        stats: stream_stats(),
    }
}

/// The voice room with `streams` streams, every one on the canvas, and two
/// people who share none.
pub fn glass_canvas(pictures: &Pictures, streams: usize) -> ShellState {
    let mut state = glass_strip(pictures, streams, 2);
    let own = state.me.room.as_ref().map(|own| own.id);
    let mut rooms = state.voice_rooms.iter();
    let room = rooms.find(|room| Some(room.id) == own);
    let shared = room.into_iter().flat_map(|room| &room.streams);
    state.watching.streams = shared
        .map(|stream| watched_stream(stream.owner, stream.source))
        .collect();
    state
}

/// A picture for every watched stream of `state`, of the sizes `sizes` one
/// after the other: bars of one colour each, so that what is cut off or
/// squeezed shows.
pub fn canvas_pictures(state: &ShellState, sizes: &[(u32, u32)]) -> Vec<StreamSurface> {
    let sizes = sizes.iter().cycle();
    let streams = state.watching.streams.iter().zip(sizes).enumerate();
    streams
        .map(|(index, (view, &(width, height)))| StreamSurface {
            owner: view.owner,
            source: view.source,
            image: bars(index as u32, width, height),
        })
        .collect()
}

/// Eight upright bars from dark to light in the hue of `index`, with a light
/// edge all around.
fn bars(index: u32, width: u32, height: u32) -> ImageData {
    const HUES: [[u32; 3]; 8] = [
        [90, 140, 255],
        [255, 150, 90],
        [120, 220, 140],
        [230, 110, 170],
        [170, 140, 250],
        [240, 210, 100],
        [90, 210, 220],
        [200, 200, 200],
    ];
    let hue = HUES[index as usize % HUES.len()];
    let pixel = |x: u32, y: u32| {
        let edge = x < 2 || y < 2 || x + 2 >= width || y + 2 >= height;
        let light = 2 + x * 8 / width;
        let part = |of: u32| if edge { 255 } else { (of * light / 10) as u8 };
        [part(hue[0]), part(hue[1]), part(hue[2]), 255]
    };
    let rows = (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y)));
    ImageData::from_rgba(rows.collect(), width, height)
}
