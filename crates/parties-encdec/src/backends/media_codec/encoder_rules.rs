//! What an encoder of the phone is asked for and what becomes of its output,
//! without a call of the system.

use core::time::Duration;
use std::collections::VecDeque;

use crate::bitstream::annexb::{parameter_sets, strip_filler_nal_units};
use crate::codec::Codec;

/// An encoder the phone has in hardware, as `MediaCodecList` describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardwareEncoder {
    /// What it encodes.
    pub codec: Codec,
    /// The name it is made by.
    pub name: String,
    /// The layouts it takes pictures in, by the numbers `COLOR_*` of
    /// `MediaCodecInfo.CodecCapabilities`.
    pub color_formats: Vec<i32>,
    /// Whether it says that it can hold a constant bitrate
    /// (`BITRATE_MODE_CBR`). One that cannot is asked for its usual mode.
    pub constant_bitrate: bool,
}

/// The first encoder of each codec in `encoders` that Parties encodes with a
/// phone ([`handled_codecs`](crate::selection::handled_codecs)): the system
/// lists them best first. One whose name cannot be handed to the system is
/// none.
#[must_use]
pub fn first_encoder_of_each_codec(encoders: Vec<HardwareEncoder>) -> Vec<HardwareEncoder> {
    let handled = |codec| matches!(codec, Codec::H264 | Codec::H265);
    super::first_of_each(encoders, |encoder| (encoder.codec, &encoder.name))
        .into_iter()
        .filter(|encoder| handled(encoder.codec))
        .collect()
}

/// How long a call waits for the access unit of its picture: about a picture
/// of a camera. An encoder that needs longer gives the unit with a later
/// call. An estimate; no phone was measured.
pub const UNIT_WAIT: Duration = Duration::from_millis(33);

/// How long the first call of an encoder waits, which powers the hardware up.
/// An estimate; no phone was measured.
pub const FIRST_UNIT_WAIT: Duration = Duration::from_millis(250);

/// How many pictures may be in an encoder without a unit coming out. One that
/// holds more has stalled.
pub const MAX_PICTURES_INSIDE: usize = 16;

/// The least distance of two pictures in the times an encoder is given, in
/// microseconds: they grow, and a time that comes back a little off still
/// says which picture it was.
pub const LEAST_DISTANCE_US: i64 = 1_000;

/// A picture in the encoder.
#[derive(Clone, Copy, Debug)]
struct Inside {
    /// The time the encoder was given for it.
    time_us: i64,
    /// The timestamp of the caller.
    timestamp: i64,
}

/// The pictures in one encoder, oldest first, and how long a call waits for
/// the unit of its own.
///
/// An encoder that keeps some pictures back for good would cost each call the
/// whole wait. So a call that waited in vain lets one more stay from then on,
/// and one that finds fewer in the encoder lets fewer stay again.
#[derive(Debug, Default)]
pub struct PicturesInside {
    /// At most [`MAX_PICTURES_INSIDE`].
    pictures: VecDeque<Inside>,
    /// The time of the last picture.
    last_us: i64,
    /// How many may stay without a wait.
    depth: usize,
    /// Whether a unit came, or a wait ran out.
    started: bool,
}

impl PicturesInside {
    /// Of an encoder that was just made.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The time to give the picture with this timestamp, which comes `now_us`
    /// after the start of the stream: later than every one before it. `None`
    /// when the encoder has stalled.
    pub fn goes_in(&mut self, now_us: i64, timestamp: i64) -> Option<i64> {
        if self.pictures.len() >= MAX_PICTURES_INSIDE {
            return None;
        }
        self.depth = self.depth.min(self.pictures.len());
        let time_us = now_us.max(self.last_us.checked_add(LEAST_DISTANCE_US)?);
        self.last_us = time_us;
        self.pictures.push_back(Inside { time_us, timestamp });
        Some(time_us)
    }

    /// A unit came out with the time `time_us`: the timestamp of its picture,
    /// or `None` when it belongs to none. The pictures before it get no unit
    /// any more: the encoder left them out, since nothing is reordered.
    pub fn came_out(&mut self, time_us: i64) -> Option<i64> {
        self.started = true;
        let latest = time_us.saturating_add(LEAST_DISTANCE_US / 2);
        let mut timestamp = None;
        while let Some(picture) = self
            .pictures
            .front()
            .filter(|picture| picture.time_us <= latest)
        {
            timestamp = Some(picture.timestamp);
            self.pictures.pop_front();
        }
        timestamp
    }

    /// Whether the call goes on waiting for a unit.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.pictures.len() > self.depth
    }

    /// The longest a call waits.
    #[must_use]
    pub const fn longest_wait(&self) -> Duration {
        if self.started {
            UNIT_WAIT
        } else {
            FIRST_UNIT_WAIT
        }
    }

    /// The wait ran out.
    pub fn waited_in_vain(&mut self) {
        self.started = true;
        self.depth += 1;
    }
}

/// After how many pictures without a keyframe the encoder is asked for one
/// again. An encoder that works on a few pictures at once makes the keyframe
/// of a later one than that it was asked with, and one that is asked with
/// every picture until it comes would make several.
pub const ASKED_AGAIN_AFTER: u32 = 10;

/// The keyframe that was asked for and has not come out yet.
#[derive(Debug)]
pub struct KeyframeWish {
    /// How many pictures went in since the encoder was asked.
    since: Option<u32>,
}

impl KeyframeWish {
    /// Of an encoder that was just made: it begins with a keyframe.
    #[must_use]
    pub const fn of_a_new_encoder() -> Self {
        Self { since: Some(0) }
    }

    /// Whether to ask the encoder before the next picture goes in; `wanted`
    /// says whether the caller wants a keyframe of it.
    pub fn asks(&mut self, wanted: bool) -> bool {
        match &mut self.since {
            None if !wanted => false,
            None => {
                self.since = Some(1);
                true
            }
            Some(since) if *since >= ASKED_AGAIN_AFTER => {
                *since = 1;
                true
            }
            Some(since) => {
                *since += 1;
                false
            }
        }
    }

    /// A keyframe came out.
    pub const fn came(&mut self) {
        self.since = None;
    }

    /// Whether one is still to come.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.since.is_some()
    }
}

/// A keyframe came without its parameter sets, and the encoder did not
/// describe its stream either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoParameterSets;

/// The access unit that leaves: `unit` without the filler an encoder with a
/// constant bitrate may pad it with, and, when it is a keyframe that has them
/// not, with the parameter sets of `description` in front. `None` when
/// nothing is left of it: the encoder left its picture out.
///
/// Whether the sets are in the keyframes already differs from phone to phone.
/// Asking for it (`KEY_PREPEND_HEADER_TO_SYNC_FRAMES`) is no way out: an
/// encoder that cannot is not started then.
///
/// # Errors
///
/// [`NoParameterSets`] for a keyframe nobody could start with.
pub fn unit_to_send(
    codec: Codec,
    unit: &[u8],
    description: &[u8],
    keyframe: bool,
) -> Result<Option<Vec<u8>>, NoParameterSets> {
    let mut stripped = Vec::new();
    let has_filler = strip_filler_nal_units(codec, unit, &mut stripped);
    let unit = if has_filler { &stripped } else { unit };
    if unit.is_empty() {
        return Ok(None);
    }
    if !keyframe || parameter_sets(codec, unit).is_some() {
        return Ok(Some(unit.to_vec()));
    }
    parameter_sets(codec, description).ok_or(NoParameterSets)?;
    Ok(Some([description, unit].concat()))
}
