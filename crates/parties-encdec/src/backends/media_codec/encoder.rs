//! The MediaCodec encoder.
//!
//! | What | How |
//! |---|---|
//! | Input | Pictures in memory, written into the buffers of the codec in the layout it says ([`InputPicture`]) |
//! | Output | [`encode`](VideoEncoder::encode) waits for the unit of its picture, for as long as such an encoder is worth waiting for ([`PicturesInside`]); what comes later is taken with [`take_finished`](VideoEncoder::take_finished) |
//! | Bitrate | Constant where the encoder says that it can, with a [`RateGuard`] for one that does not hold it |
//! | Keyframes | One at the start, one when asked for ([`KeyframeWish`]), and one at the long interval of the streams. Each has its parameter sets ([`unit_to_send`]) |
//! | Order | No B-frames |
//! | A failure | The call that met it says why, and the encoder is lost after it: the pipeline goes on with another |

use std::borrow::Cow;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ndk::media::media_format::MediaFormat;

use super::codec::{Failure, Output, OutputBuffer, RunningCodec, side};
use super::encoder_rules::{
    HardwareEncoder, KeyframeWish, PicturesInside, first_encoder_of_each_codec, unit_to_send,
};
use super::input_picture::InputPicture;
use super::picture_layout::OutputFormat;
use super::{color_format_to_ask_for, mime_type};
use crate::codec::{Backend, Codec, CodecSet};
use crate::config::{EncoderConfig, KEYFRAME_INTERVAL_MS};
use crate::encoder::{EncoderInfo, VideoEncoder};
use crate::error::{CreateError, EncodeError};
use crate::frame::{EncodedFrame, GpuFrame, I420Frame, Surface};
use crate::limits::MAX_ENCODED_FRAME_BYTES;
use crate::rate_control::RateGuard;
use crate::registry::EncoderFactory;

const BACKEND: Backend = Backend::MediaCodec;

/// How long a call waits for a free input buffer. One that has none for this
/// long has stalled.
const INPUT_WAIT: Duration = Duration::from_millis(100);

/// The most bytes that describe a stream: its parameter sets are well under a
/// hundred.
const MAX_DESCRIPTION_BYTES: usize = 4096;

/// The numbers of `MediaFormat` and `MediaCodecInfo.EncoderCapabilities`.
mod number {
    /// `BITRATE_MODE_CBR`.
    pub const CONSTANT_BITRATE: i32 = 2;
    /// `COLOR_STANDARD_BT709`.
    pub const BT709: i32 = 1;
    /// `COLOR_TRANSFER_SDR_VIDEO`.
    pub const SDR_VIDEO: i32 = 3;
    /// `COLOR_RANGE_LIMITED`.
    pub const LIMITED: i32 = 2;
    /// `KEY_PRIORITY`: the unit is wanted now, not at the best efficiency.
    pub const REAL_TIME: i32 = 0;
}

/// What `encoder` is started with.
fn start_format(encoder: &HardwareEncoder, config: &EncoderConfig) -> MediaFormat {
    let mut format = MediaFormat::new();
    format.set_str("mime", mime_type(encoder.codec));
    let interval = i32::try_from(KEYFRAME_INTERVAL_MS / 1000).unwrap_or(i32::MAX);
    let color_format = color_format_to_ask_for(&encoder.color_formats);
    for (name, value) in [
        ("width", side(config.width)),
        ("height", side(config.height)),
        ("color-format", color_format),
        ("color-standard", number::BT709),
        ("color-transfer", number::SDR_VIDEO),
        ("color-range", number::LIMITED),
        ("frame-rate", side(config.fps)),
        ("bitrate", side(config.bitrate)),
        ("i-frame-interval", interval),
        ("max-bframes", 0),
        ("latency", 1),
        ("priority", number::REAL_TIME),
    ] {
        format.set_i32(name, value);
    }
    if encoder.constant_bitrate {
        format.set_i32("bitrate-mode", number::CONSTANT_BITRATE);
    }
    format
}

/// A change of a running encoder.
fn parameter(name: &str, value: i32) -> MediaFormat {
    let mut format = MediaFormat::new();
    format.set_i32(name, value);
    format
}

/// The picture of `frame`, which has to be in memory.
fn in_memory(frame: &GpuFrame) -> Result<Cow<'_, I420Frame>, EncodeError> {
    let unsupported = || EncodeError::UnsupportedSurface {
        backend: BACKEND,
        kind: frame.surface.kind(),
    };
    match &frame.surface {
        Surface::I420(picture) => Ok(Cow::Borrowed(picture)),
        Surface::Nv12(picture) => picture.to_i420().map(Cow::Owned).map_err(|_| unsupported()),
        _ => Err(unsupported()),
    }
}

/// An encoder of the phone. See the module documentation.
pub struct MediaCodecEncoder {
    /// `None` once it failed.
    codec: Option<RunningCodec>,
    info: EncoderInfo,
    picture: InputPicture,
    guard: RateGuard,
    started: Instant,
    inside: PicturesInside,
    wish: KeyframeWish,
    /// The parameter sets the encoder said last.
    description: Vec<u8>,
    /// What came out and was not taken yet: as many as were inside at most,
    /// since each call that puts one in takes one out.
    finished: VecDeque<EncodedFrame>,
    /// The picture as the codec takes it, reused.
    staging: Vec<u8>,
}

impl MediaCodecEncoder {
    /// Makes and starts the codec of `encoder` for `config`, which is
    /// normalized ([`EncoderConfig::normalized`]).
    ///
    /// # Errors
    ///
    /// [`CreateError::Unavailable`] and [`CreateError::Backend`] when the
    /// system does not make or start it: every instance is in use, or it does
    /// not take the size. [`CreateError::Unavailable`] also when it takes its
    /// pictures in a layout that is not known.
    pub fn new(encoder: &HardwareEncoder, config: &EncoderConfig) -> Result<Self, CreateError> {
        let format = start_format(encoder, config);
        let codec = RunningCodec::start_encoder(&encoder.name, &format)?;
        let asked = color_format_to_ask_for(&encoder.color_formats);
        let said = codec.input_layout();
        let layout = OutputFormat {
            color_format: said.color_format.or(Some(asked)),
            ..said
        };
        let size = (config.width, config.height);
        let picture = InputPicture::of(&layout, size).map_err(|_| CreateError::Unavailable {
            backend: BACKEND,
            reason: "it takes its pictures in a layout that is not known",
        })?;
        Ok(Self {
            codec: Some(codec),
            info: EncoderInfo {
                backend: BACKEND,
                codec: encoder.codec,
                width: config.width,
                height: config.height,
            },
            picture,
            guard: RateGuard::new(config.bitrate),
            started: Instant::now(),
            inside: PicturesInside::new(),
            wish: KeyframeWish::of_a_new_encoder(),
            description: Vec::new(),
            finished: VecDeque::new(),
            staging: Vec::new(),
        })
    }

    /// The codec, while it works.
    fn codec(&self) -> Result<&RunningCodec, EncodeError> {
        self.codec
            .as_ref()
            .ok_or(EncodeError::DeviceLost { backend: BACKEND })
    }

    /// Takes everything that came out.
    fn take_ready(&mut self) -> Result<(), EncodeError> {
        while let Some(output) = self.codec()?.output()? {
            match output {
                Output::Buffer(buffer) if buffer.is_description() => {
                    self.description = self.codec()?.read(buffer, |bytes| {
                        let sane = bytes.len() <= MAX_DESCRIPTION_BYTES;
                        sane.then(|| bytes.to_vec())
                            .ok_or_else(|| Failure::misbehaved("the description of the stream"))
                    })?;
                }
                Output::Buffer(buffer) if buffer.is_empty() => self.codec()?.give_back(buffer)?,
                Output::Buffer(buffer) => self.take_unit(buffer)?,
                // How the pictures lie is asked once, at the start.
                Output::Format(_) => {}
            }
        }
        Ok(())
    }

    fn take_unit(&mut self, buffer: OutputBuffer) -> Result<(), EncodeError> {
        let (codec, keyframe) = (self.info.codec, buffer.is_keyframe());
        let data = self.codec()?.read(buffer, |bytes| {
            if bytes.len() > MAX_ENCODED_FRAME_BYTES {
                return Err(Failure::misbehaved("a unit larger than there are"));
            }
            unit_to_send(codec, bytes, &self.description, keyframe)
                .map_err(|_| Failure::misbehaved("a keyframe without its parameter sets"))
        })?;
        let timestamp = self
            .inside
            .came_out(buffer.time_us)
            .ok_or_else(|| Failure::misbehaved("a unit of no picture"))?;
        let Some(data) = data else {
            return Ok(());
        };
        self.guard.sent(data.len());
        if keyframe {
            self.wish.came();
        }
        self.finished.push_back(EncodedFrame {
            codec,
            keyframe,
            timestamp,
            data,
        });
        Ok(())
    }

    /// An input buffer that is free, once one is.
    fn input(&mut self) -> Result<usize, EncodeError> {
        let deadline = Instant::now() + INPUT_WAIT;
        loop {
            self.take_ready()?;
            let codec = self.codec()?;
            if let Some(input) = codec.input() {
                return Ok(input);
            }
            if !codec.wait(deadline, true) {
                return Err(Failure::misbehaved("the encoder takes no picture").into());
            }
        }
    }

    /// Gives the codec `picture` and waits for its unit as long as this codec
    /// is worth waiting for.
    fn encode_picture(
        &mut self,
        picture: &I420Frame,
        timestamp: i64,
        force_keyframe: bool,
    ) -> Result<(), EncodeError> {
        let input = self.input()?;
        if self.wish.asks(force_keyframe) {
            let request = parameter("request-sync", 0);
            self.codec()?.set_parameters(request)?;
        }
        let now_us = self.now_us();
        let time_us = self
            .inside
            .goes_in(now_us, timestamp)
            .ok_or_else(|| Failure::misbehaved("the encoder takes pictures and gives no unit"))?;
        self.picture.write(picture, &mut self.staging);
        self.codec()?.queue(input, &self.staging, time_us)?;

        let deadline = Instant::now() + self.inside.longest_wait();
        loop {
            self.take_ready()?;
            if !self.inside.waits() {
                return Ok(());
            }
            if !self.codec()?.wait(deadline, false) {
                self.inside.waited_in_vain();
                return Ok(());
            }
        }
    }

    fn now_us(&self) -> i64 {
        i64::try_from(self.started.elapsed().as_micros()).unwrap_or(i64::MAX)
    }

    /// `result`, after which a codec that failed is gone: it does nothing any
    /// more.
    fn settled<T>(&mut self, result: Result<T, EncodeError>) -> Result<T, EncodeError> {
        if result.is_err() {
            self.codec = None;
            self.finished.clear();
        }
        result
    }
}

impl VideoEncoder for MediaCodecEncoder {
    fn encode(
        &mut self,
        frame: &GpuFrame,
        force_keyframe: bool,
    ) -> Result<Option<EncodedFrame>, EncodeError> {
        let (width, height) = (self.info.width, self.info.height);
        // An odd side was rounded up when the encoder was made.
        let even = |side: u32| side.next_multiple_of(2);
        if (even(frame.width), even(frame.height)) != (width, height) {
            return Err(EncodeError::FrameSize {
                backend: BACKEND,
                expected_width: width,
                expected_height: height,
                width: frame.width,
                height: frame.height,
            });
        }
        let picture = in_memory(frame)?;
        let now_us = self.now_us();
        if self.guard.admits(now_us) {
            let encoded = self.encode_picture(&picture, frame.timestamp, force_keyframe);
            self.settled(encoded)?;
        }
        Ok(self.finished.pop_front())
    }

    fn take_finished(&mut self) -> Option<EncodedFrame> {
        // A failure is said by the next call that can.
        let taken = self.take_ready();
        let _ = self.settled(taken);
        self.finished.pop_front()
    }

    fn owes_keyframe(&self) -> bool {
        self.wish.is_open()
    }

    fn set_bitrate(&mut self, bits_per_second: u32) {
        self.guard.set_bitrate(bits_per_second);
        if let Some(codec) = &self.codec {
            // One that refuses keeps its rate, and the guard holds it to this
            // one.
            let _ = codec.set_parameters(parameter("video-bitrate", side(bits_per_second)));
        }
    }

    fn info(&self) -> EncoderInfo {
        self.info
    }
}

impl core::fmt::Debug for MediaCodecEncoder {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MediaCodecEncoder")
            .field("info", &self.info)
            .field("picture", &self.picture)
            .field("works", &self.codec.is_some())
            .finish_non_exhaustive()
    }
}

/// Makes [`MediaCodecEncoder`]s for the
/// [`Registry`](crate::registry::Registry), with the encoders the phone was
/// found to have.
#[derive(Clone, Debug)]
pub struct MediaCodecEncoderFactory {
    /// At most one for each codec.
    encoders: Vec<HardwareEncoder>,
}

impl MediaCodecEncoderFactory {
    /// Of the first encoder of each codec in `encoders`
    /// ([`first_encoder_of_each_codec`]).
    #[must_use]
    pub fn new(encoders: Vec<HardwareEncoder>) -> Self {
        Self {
            encoders: first_encoder_of_each_codec(encoders),
        }
    }
}

impl EncoderFactory for MediaCodecEncoderFactory {
    fn backend(&self) -> Backend {
        BACKEND
    }

    fn codecs(&self) -> Option<CodecSet> {
        let codecs: CodecSet = self.encoders.iter().map(|encoder| encoder.codec).collect();
        (!codecs.is_empty()).then_some(codecs)
    }

    fn create(
        &self,
        config: &EncoderConfig,
        codec: Codec,
    ) -> Result<Box<dyn VideoEncoder>, CreateError> {
        let encoder = self
            .encoders
            .iter()
            .find(|encoder| encoder.codec == codec)
            .ok_or(CreateError::UnsupportedCodec {
                backend: BACKEND,
                codec,
            })?;
        Ok(Box::new(MediaCodecEncoder::new(encoder, config)?))
    }
}
