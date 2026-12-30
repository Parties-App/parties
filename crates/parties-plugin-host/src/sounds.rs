//! The sounds of a plugin (docs/architecture/21-plugins.md, section 6.4):
//! what waits of them, and when which frame is due. It takes the time as an
//! argument.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Waker;
use std::time::Instant;

use crate::held::Held;
use crate::limits::{FRAME, FRAME_SAMPLES, MAX_SOUND_BEHIND, SOUND_AHEAD, SOUND_HERTZ};
use crate::world::{ActivityId, EndReason, Layout, SoundEnd, SoundId};

const SAMPLE_LEN: usize = size_of::<i16>();

/// One frame for the room of an activity.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) sound: SoundId,
    pub(crate) activity: ActivityId,
    pub(crate) samples: Vec<i16>,
}

/// How many samples of each channel the room was sent.
#[derive(Clone, Debug, Default)]
pub(crate) struct Position(Arc<AtomicU64>);

impl Position {
    /// In milliseconds of sound.
    pub(crate) fn ms(&self) -> u64 {
        self.0.load(Ordering::Relaxed) * 1000 / u64::from(SOUND_HERTZ)
    }

    fn sent(&self, samples: usize) {
        self.0.fetch_add(samples as u64, Ordering::Relaxed);
    }
}

/// What the plugin wrote is to be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Room {
    /// So many bytes fit.
    Bytes(usize),
    /// None fit. Whoever asked is woken when some do.
    Full,
    /// The sound is over.
    Over,
}

#[derive(Debug)]
struct Playing {
    id: SoundId,
    layout: Layout,
    waiting: VecDeque<u8>,
    /// Nothing more is written.
    is_closed: bool,
    is_paused: bool,
    /// When the next frame is due, or when the last one was heard.
    next_at: Instant,
    position: Position,
    /// Wakes whoever has more of it.
    writer: Option<Waker>,
    _held: Held,
}

/// All that a plugin plays, at most one sound for each activity.
#[derive(Debug, Default)]
pub(crate) struct Sounds {
    playing: BTreeMap<ActivityId, Playing>,
    /// When the last frame of the sound before was heard, while its activity
    /// runs. A new sound for every frame is no faster than one for all.
    free_at: BTreeMap<ActivityId, Instant>,
    /// The ends the server was not told of yet.
    over: Vec<SoundEnd>,
}

fn channels(layout: Layout) -> usize {
    match layout {
        Layout::Mono => 1,
        Layout::Stereo => 2,
    }
}

/// The bytes that wait of a sound at most.
pub(crate) fn most_waiting(layout: Layout) -> usize {
    let frames = SOUND_AHEAD.as_millis() / FRAME.as_millis();
    frames as usize * frame_len(layout)
}

fn frame_len(layout: Layout) -> usize {
    FRAME_SAMPLES * channels(layout) * SAMPLE_LEN
}

impl Sounds {
    pub(crate) fn has(&self, activity: ActivityId) -> bool {
        self.playing.contains_key(&activity)
    }

    pub(crate) fn len(&self) -> usize {
        self.playing.len()
    }

    /// Begins a sound of an activity that has none. `held` is the room for
    /// what waits of it.
    pub(crate) fn start(
        &mut self,
        activity: ActivityId,
        id: SoundId,
        layout: Layout,
        held: Held,
        now: Instant,
    ) -> Position {
        let position = Position::default();
        let free_at = self.free_at.get(&activity).copied();
        let sound = Playing {
            id,
            layout,
            waiting: VecDeque::new(),
            is_closed: false,
            is_paused: false,
            next_at: free_at.map_or(now, |free_at| free_at.max(now)),
            position: position.clone(),
            writer: None,
            _held: held,
        };
        self.playing.insert(activity, sound);
        position
    }

    fn find(&mut self, id: SoundId) -> Option<&mut Playing> {
        self.playing.values_mut().find(|sound| sound.id == id)
    }

    /// How much more of a sound is taken now.
    pub(crate) fn room(&mut self, id: SoundId, writer: &Waker) -> Room {
        let Some(sound) = self.find(id) else {
            return Room::Over;
        };
        let room = most_waiting(sound.layout) - sound.waiting.len();
        if room == 0 {
            sound.writer = Some(writer.clone());
            return Room::Full;
        }
        Room::Bytes(room)
    }

    /// More of a sound, as much as [`room`](Self::room) said at most.
    pub(crate) fn write(&mut self, id: SoundId, bytes: &[u8]) {
        if let Some(sound) = self.find(id) {
            let room = most_waiting(sound.layout) - sound.waiting.len();
            sound.waiting.extend(&bytes[..bytes.len().min(room)]);
        }
    }

    /// Nothing more comes of a sound.
    pub(crate) fn close(&mut self, id: SoundId) {
        if let Some(sound) = self.find(id) {
            sound.is_closed = true;
            // Half a sample is none.
            let whole = channels(sound.layout) * SAMPLE_LEN;
            let len = sound.waiting.len();
            sound.waiting.truncate(len - len % whole);
        }
    }

    pub(crate) fn pause(&mut self, id: SoundId) {
        if let Some(sound) = self.find(id) {
            sound.is_paused = true;
        }
    }

    pub(crate) fn resume(&mut self, id: SoundId, now: Instant) {
        if let Some(sound) = self.find(id)
            && std::mem::take(&mut sound.is_paused)
        {
            // What was due meanwhile is not made up for.
            sound.next_at = sound.next_at.max(now);
        }
    }

    /// The plugin lets go of a sound. None if it was over before.
    pub(crate) fn stop(&mut self, id: SoundId) -> Option<SoundEnd> {
        let mut playing = self.playing.iter();
        let (activity, _) = playing.find(|(_, sound)| sound.id == id)?;
        self.end(*activity, EndReason::Stopped)
    }

    /// An activity is over, and its sound with it.
    pub(crate) fn cut_off(&mut self, activity: ActivityId) -> Option<SoundEnd> {
        let end = self.end(activity, EndReason::CutOff);
        self.free_at.remove(&activity);
        end
    }

    /// The run is over, and all sounds with it.
    pub(crate) fn cut_off_all(&mut self) {
        while let Some((activity, _)) = self.playing.first_key_value() {
            self.cut_off(*activity);
        }
    }

    fn end(&mut self, activity: ActivityId, reason: EndReason) -> Option<SoundEnd> {
        let sound = self.playing.remove(&activity)?;
        self.free_at.insert(activity, sound.next_at);
        if let Some(writer) = sound.writer {
            writer.wake();
        }
        let sound = sound.id;
        let end = SoundEnd {
            activity,
            sound,
            reason,
        };
        self.over.push(end);
        Some(end)
    }

    /// The ends since this was asked last.
    pub(crate) fn over(&mut self) -> Vec<SoundEnd> {
        std::mem::take(&mut self.over)
    }

    /// When there is something to do next.
    pub(crate) fn next_at(&self) -> Option<Instant> {
        let playing = self.playing.values().filter(|sound| sound.has_next());
        playing.map(|sound| sound.next_at).min()
    }

    /// The frames whose time has come, in their order.
    pub(crate) fn due(&mut self, now: Instant) -> Vec<Frame> {
        let mut due = Vec::new();
        for (activity, sound) in &mut self.playing {
            // Behind by more than this it goes on from now instead of sending
            // everything at once.
            if sound.next_at + MAX_SOUND_BEHIND < now {
                sound.next_at = now;
            }
            while sound.next_at <= now && sound.has_frame() {
                due.push(Frame {
                    sound: sound.id,
                    activity: *activity,
                    samples: sound.take_frame(),
                });
                sound.next_at += FRAME;
            }
        }
        due
    }

    /// The sounds of which everything was sent and heard.
    pub(crate) fn finished(&mut self, now: Instant) -> Vec<SoundEnd> {
        let playing = self.playing.iter();
        let finished = playing.filter(|(_, sound)| sound.is_finished() && sound.next_at <= now);
        let finished: Vec<_> = finished.map(|(activity, _)| *activity).collect();
        let ends = finished.into_iter();
        ends.filter_map(|activity| self.end(activity, EndReason::Finished))
            .collect()
    }
}

impl Playing {
    fn is_finished(&self) -> bool {
        self.is_closed && self.waiting.is_empty()
    }

    fn has_frame(&self) -> bool {
        let is_there = self.waiting.len() >= frame_len(self.layout);
        !self.is_paused && (is_there || (self.is_closed && !self.waiting.is_empty()))
    }

    fn has_next(&self) -> bool {
        self.has_frame() || self.is_finished()
    }

    /// The next frame, with silence behind the end of the sound.
    fn take_frame(&mut self) -> Vec<i16> {
        let len = frame_len(self.layout).min(self.waiting.len());
        let bytes: Vec<u8> = self.waiting.drain(..len).collect();
        let (samples, _) = bytes.as_chunks::<SAMPLE_LEN>();
        let samples = samples.iter().map(|sample| i16::from_le_bytes(*sample));
        let mut samples: Vec<_> = samples.collect();
        self.position.sent(samples.len() / channels(self.layout));
        samples.resize(FRAME_SAMPLES * channels(self.layout), 0);
        if let Some(writer) = self.writer.take() {
            writer.wake();
        }
        samples
    }
}

#[cfg(test)]
mod tests;
