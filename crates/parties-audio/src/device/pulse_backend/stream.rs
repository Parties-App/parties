//! An open stream of the sound server.
//!
//! The callbacks run on the thread of the stream's connection. They move
//! samples between the ring and the buffer of a message, by the code every
//! backend shares (`callback`); around them `pulseaudio` takes a lock nobody
//! else wants while a stream runs, and uses its buffers again.

use core::pin::Pin;
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::{Context, Poll};
use std::ffi::CString;
use std::sync::Arc;
use std::time::Instant;

use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{
    ChannelMap, ChannelPosition, PlaybackStreamParams, RecordStreamParams, SampleFormat, SampleSpec,
};
use pulseaudio::{PlaybackSource, RecordSink};

use super::devices::{Device, Listing, Place};
use super::server::{Connection, deadline, wait};
use crate::constants::SAMPLE_RATE;
use crate::device::{
    AudioStream, CaptureStream, DeviceError, DeviceInfo, Direction, PlaybackStream, StreamHealth,
    StreamStatus, callback, ring_capacity,
};
use crate::priority::RaisePriority;
use crate::ring::{SampleConsumer, SampleProducer, sample_ring};

const SAMPLE_BYTES: u32 = 4;

/// A frame of a playback stream.
const FRAME_BYTES: usize = bytes(1, 2) as usize;

/// How many frames the server asks for or gives at once at the least: 10 ms,
/// the length of a block. PipeWire rounds it to what its devices run at, 512
/// frames as a rule.
const PERIOD_FRAMES: u32 = SAMPLE_RATE / 100;

/// The period of a playback stream as the writer of the ring is told it, when
/// the server's own is no longer. PipeWire says [`PERIOD_FRAMES`] and may take
/// 1024 at a time all the same: in a virtual machine, or where the user set
/// it so. Two of these are what the writer keeps ready, and cover that.
const TOLD_PERIOD_FRAMES: u32 = 640;

/// How much sound a playback stream may have between the callback and the
/// speakers, that of the device included. Of the lengths that were tried this
/// was the shortest that kept a tone whole on both servers
/// (`docs/spikes/021-voice-on-linux.md`).
const PLAYBACK_PERIODS: u32 = 4;

/// How much of what the server asks for may wait for sound to come. Its
/// buffer holds two requests at the least, so it still has one to play
/// then, and asks again when it has. Were it left with less than it starts
/// from, it would play nothing, ask for nothing, and stay silent for good.
const MAY_WAIT_BYTES: usize = bytes(PERIOD_FRAMES, 2) as usize;

const fn bytes(frames: u32, channels: u32) -> u32 {
    frames * channels * SAMPLE_BYTES
}

const fn format(channels: u8) -> SampleSpec {
    SampleSpec {
        format: SampleFormat::Float32Le,
        channels,
        sample_rate: SAMPLE_RATE,
    }
}

/// A stream is opened stopped, the device is asked for a period that suits
/// the stream, and it stays on the device it was opened on or ends with it.
///
/// A server moves the streams of its default device along when that changes,
/// and those of a device that went away to another one, and `pulseaudio` 0.3
/// does not tell. Speakers the user chose would be left for others. And the
/// microphone could become the monitor of the speakers, and the room would
/// hear what the computer plays.
fn flags() -> StreamFlags {
    StreamFlags {
        start_corked: true,
        adjust_latency: true,
        no_move: true,
        ..StreamFlags::default()
    }
}

/// The name of a device for the server: it came from there.
fn name(device: &Device) -> Result<CString, DeviceError> {
    CString::new(device.info.id.0.as_str())
        .map_err(|_| DeviceError::NotFound(device.info.id.clone()))
}

/// Held by a callback. The callbacks go when the connection ends, whoever
/// ended it, and then the stream is over.
struct Ending(Arc<StreamHealth>);

impl Drop for Ending {
    fn drop(&mut self) {
        self.0.set_status(StreamStatus::Lost);
    }
}

struct Microphone {
    samples: SampleProducer,
    health: Ending,
    priority: RaisePriority,
}

impl RecordSink for Microphone {
    fn write(&mut self, data: &[u8]) {
        self.priority.once();
        let (samples, _) = data.as_chunks();
        let health = &self.health.0;
        callback::capture(samples, 1, &mut self.samples, health, f32::from_le_bytes);
    }
}

struct Speakers {
    samples: SampleConsumer,
    /// A stopped stream has a buffer to fill too. Filled before the start, it
    /// would take the first sound of the ring before there is any.
    started: Arc<AtomicBool>,
    health: Ending,
    priority: RaisePriority,
}

impl PlaybackSource for Speakers {
    /// Gives what the ring has, up to what is asked for. A server that was
    /// late asks for more than a period at once, and still has sound of its
    /// own: up to [`MAY_WAIT_BYTES`] it gets with its next request, and no
    /// silence is put between. What is missing beyond that is silence.
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, data: &mut [u8]) -> Poll<usize> {
        let this = self.get_mut();
        if !this.started.load(Ordering::Relaxed) {
            // The start itself makes the thread ask again.
            return Poll::Pending;
        }
        let ready = this.samples.available() / 2 * FRAME_BYTES;
        let due = data.len().saturating_sub(MAY_WAIT_BYTES);
        let given = ready.max(due).min(data.len());
        if given == 0 {
            // `pulseaudio` asks again when the server does.
            return Poll::Pending;
        }
        this.priority.once();
        let (samples, _) = data[..given].as_chunks_mut();
        let health = &this.health.0;
        callback::playback(samples, 2, &mut this.samples, health, f32::to_le_bytes);
        Poll::Ready(given)
    }
}

enum Handle {
    Capture(pulseaudio::RecordStream),
    Playback(pulseaudio::PlaybackStream, Arc<AtomicBool>),
}

/// A new stream, and where the server put it.
pub(super) struct Opened<S> {
    pub(super) stream: S,
    pub(super) place: Place,
    pub(super) health: Arc<StreamHealth>,
}

struct PulseStream {
    // Before the connection, which ends what is left of it.
    handle: Handle,
    connection: Connection,
    place: Place,
    health: Arc<StreamHealth>,
}

impl PulseStream {
    /// Whether the stream went with its device.
    fn is_gone(&self, deadline: Instant) -> bool {
        let direction = match self.handle {
            Handle::Capture(_) => Direction::Capture,
            Handle::Playback(..) => Direction::Playback,
        };
        Listing::read(&self.connection, direction, deadline)
            .is_ok_and(|listing| !self.place.stands(&listing))
    }
}

impl AudioStream for PulseStream {
    fn device(&self) -> &DeviceInfo {
        &self.place.device.info
    }

    /// A device that went since the stream was opened is said by the health:
    /// it may be back before the devices are listed next, and an error would
    /// be the last that is heard of it.
    fn start(&mut self) -> Result<(), DeviceError> {
        let deadline = deadline();
        let started = match &self.handle {
            Handle::Capture(stream) => wait(stream.uncork(), deadline),
            Handle::Playback(stream, started) => {
                started.store(true, Ordering::Relaxed);
                wait(stream.uncork(), deadline)
            }
        };
        if started.is_err() && self.is_gone(deadline) {
            self.health.set_status(StreamStatus::Lost);
            return Ok(());
        }
        started
    }

    fn stop(&mut self) -> Result<(), DeviceError> {
        match &self.handle {
            Handle::Capture(stream) => wait(stream.cork(), deadline()),
            Handle::Playback(stream, started) => {
                started.store(false, Ordering::Relaxed);
                wait(stream.cork(), deadline())
            }
        }
    }

    fn health(&self) -> &Arc<StreamHealth> {
        &self.health
    }
}

/// A stream whose device went before it could be used.
struct LostStream {
    device: DeviceInfo,
    health: Arc<StreamHealth>,
}

impl LostStream {
    fn new(device: Device) -> Box<Self> {
        let health = Arc::new(StreamHealth::default());
        health.set_status(StreamStatus::Lost);
        Box::new(Self {
            device: device.info,
            health,
        })
    }
}

impl AudioStream for LostStream {
    fn device(&self) -> &DeviceInfo {
        &self.device
    }

    fn start(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn health(&self) -> &Arc<StreamHealth> {
        &self.health
    }
}

pub(super) fn lost_capture(device: Device) -> CaptureStream {
    let (_, samples) = sample_ring(ring_capacity(SAMPLE_RATE, 1));
    CaptureStream {
        stream: LostStream::new(device),
        samples,
        sample_rate: SAMPLE_RATE,
    }
}

pub(super) fn lost_playback(device: Device) -> PlaybackStream {
    let (samples, _) = sample_ring(ring_capacity(SAMPLE_RATE, 2));
    PlaybackStream {
        stream: LostStream::new(device),
        samples,
        sample_rate: SAMPLE_RATE,
        period_frames: None,
    }
}

pub(super) fn capture(
    connection: Connection,
    device: &Device,
    deadline: Instant,
) -> Result<Opened<CaptureStream>, DeviceError> {
    let (producer, samples) = sample_ring(ring_capacity(SAMPLE_RATE, 1));
    let health = Arc::new(StreamHealth::default());
    let params = RecordStreamParams {
        sample_spec: format(1),
        channel_map: ChannelMap::new([ChannelPosition::Mono]),
        source_name: Some(name(device)?),
        buffer_attr: BufferAttr {
            fragment_size: bytes(PERIOD_FRAMES, 1),
            ..BufferAttr::default()
        },
        flags: flags(),
        ..RecordStreamParams::default()
    };
    let microphone = Microphone {
        samples: producer,
        health: Ending(Arc::clone(&health)),
        priority: RaisePriority::new(),
    };
    let opening = connection.client().create_record_stream(params, microphone);
    let stream = wait(opening, deadline)?;
    // Of a microphone it is the source, whatever the crate calls it.
    let place = Place {
        device: device.clone(),
        at: stream.sink(),
    };
    let stream = PulseStream {
        handle: Handle::Capture(stream),
        connection,
        place: place.clone(),
        health: Arc::clone(&health),
    };
    Ok(Opened {
        stream: CaptureStream {
            stream: Box::new(stream),
            samples,
            sample_rate: SAMPLE_RATE,
        },
        place,
        health,
    })
}

pub(super) fn playback(
    connection: Connection,
    device: &Device,
    deadline: Instant,
) -> Result<Opened<PlaybackStream>, DeviceError> {
    let (samples, consumer) = sample_ring(ring_capacity(SAMPLE_RATE, 2));
    let health = Arc::new(StreamHealth::default());
    let started = Arc::new(AtomicBool::new(false));
    let params = PlaybackStreamParams {
        sample_spec: format(2),
        channel_map: ChannelMap::new([ChannelPosition::FrontLeft, ChannelPosition::FrontRight]),
        sink_name: Some(name(device)?),
        buffer_attr: BufferAttr {
            target_length: bytes(PERIOD_FRAMES * PLAYBACK_PERIODS, 2),
            minimum_request_length: bytes(PERIOD_FRAMES, 2),
            pre_buffering: bytes(PERIOD_FRAMES, 2),
            ..BufferAttr::default()
        },
        flags: flags(),
        ..PlaybackStreamParams::default()
    };
    let speakers = Speakers {
        samples: consumer,
        started: Arc::clone(&started),
        health: Ending(Arc::clone(&health)),
        priority: RaisePriority::new(),
    };
    let opening = connection.client().create_playback_stream(params, speakers);
    let stream = wait(opening, deadline)?;
    let period = stream.buffer_attr().minimum_request_length / bytes(1, 2);
    let place = Place {
        device: device.clone(),
        at: stream.sink(),
    };
    let stream = PulseStream {
        handle: Handle::Playback(stream, started),
        connection,
        place: place.clone(),
        health: Arc::clone(&health),
    };
    Ok(Opened {
        stream: PlaybackStream {
            stream: Box::new(stream),
            samples,
            sample_rate: SAMPLE_RATE,
            period_frames: Some(period.max(TOLD_PERIOD_FRAMES)),
        },
        place,
        health,
    })
}
