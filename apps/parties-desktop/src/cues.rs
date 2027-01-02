//! Playing the interface sounds: a small output of its own.
//!
//! `parties-audio` has the cues and a player that mixes them ([`CuePlayer`]);
//! the engine's audio service does not play them (its devices run only while
//! the user is in a voice room, and it has no way in for a cue). So the shell
//! plays them, on an output stream of its own that is open only while a cue
//! sounds:
//!
//! ```text
//! play(cue) -> queue -> cue thread: CuePlayer -> (resampler) -> ring -> output device
//! ```
//!
//! The thread owns the audio backend (some systems want a stream to stay
//! on the thread that opened it). It sleeps while nothing plays. While a
//! device is open it keeps the device's ring filled to a target
//! ([`target_frames`]), looking every [`TICK`]: the device's own
//! consumption paces it, not a clock of the thread, so the two never drift
//! apart. The ring is filled to the target with the start of the cue
//! before the device starts, because WASAPI's first callback takes its
//! whole buffer (more than two periods) at once. The device is closed
//! [`LINGER`] after the last cue ended.
//!
//! The sounds of plugins ([`PluginSound`]) go the same way. The pages say when,
//! so they have a count of their own among what waits ([`PLUGIN_SOUND_QUEUE`])
//! and voices of their own in the player: no cue finds its place taken. They are
//! read before they come here. Where no device opens, they try none for a while
//! ([`PLUGIN_SOUNDS_REST`]).
//!
//! When the device ran dry anyway, the thread says so in the log
//! ([`DROPOUT_LOG_INTERVAL`]): that is what a crackling cue sounds like.
//!
//! The device is the system's default output. The output device the user
//! chose for voice is the engine's to open; cues follow it once the engine
//! plays them.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parties_audio::constants::SAMPLE_RATE;
use parties_audio::device::{
    AudioBackend, DeviceChoice, PlaybackStream, StreamStatus, ring_capacity, start_lead_frames,
};
use parties_audio::diagnostics::{DropoutLog, Dropouts};
use parties_audio::resample::Resampler;
use parties_audio::sounds::{Cue, CuePlayer, PluginSound, SoundBank};

use crate::services::{CueSink, StillWanted};

/// How many cues may wait for the thread. One more is dropped: a burst of
/// sounds is noise, not information.
pub const CUE_QUEUE: usize = 16;

/// How many sounds of plugins may wait beside them, as many as play at once. One
/// more is dropped.
pub const PLUGIN_SOUND_QUEUE: usize = parties_audio::sounds::MAX_PLAYING_PLUGIN_SOUNDS;

/// How long the thread waits between two looks at the device while one is
/// open. `std::thread::sleep` keeps it to a millisecond or so on Windows,
/// where a wait on the queue with a timeout of 10 ms was measured to last
/// 12 to 21 ms.
pub const TICK: Duration = Duration::from_millis(5);

/// How long the device stays open after the last cue ended, so that two
/// cues in a row do not open it twice.
pub const LINGER: Duration = Duration::from_millis(500);

/// How long a started device may take nothing before it is given up. A
/// Bluetooth headset may need a good second to open.
const STALLED: Duration = Duration::from_secs(3);

/// The least sound queued for the first callbacks of a device, when its
/// period does not ask for more.
const LEAD_FLOOR: Duration = Duration::from_millis(30);

/// How long sounds of plugins are left out after a device did not open. Each
/// would try it again and have a warning in the log, and a page sets their pace.
const PLUGIN_SOUNDS_REST: Duration = Duration::from_secs(5);

/// How often at most the log says that the device ran dry.
pub const DROPOUT_LOG_INTERVAL: Duration = Duration::from_secs(10);

/// The most frames mixed in one go: 100 ms, the length of a device's ring.
const MAX_FRAMES: usize = SAMPLE_RATE as usize / 10;

/// The frames of device-rate sound the resampler writes in one call.
const RESAMPLED_FRAMES: usize = 4096;

/// How much sound the thread keeps queued for a device at `sample_rate`
/// whose period is `period_frames`, in frames at that rate: what its first
/// callback takes ([`start_lead_frames`], at least [`LEAD_FLOOR`]), and
/// two [`TICK`]s more for the thread's own schedule. Never more than fits
/// in the ring with 10 ms to spare.
#[must_use]
pub fn target_frames(sample_rate: u32, period_frames: Option<u32>) -> usize {
    let frames = |duration: Duration| {
        usize::try_from(duration.as_micros() * u128::from(sample_rate) / 1_000_000)
            .unwrap_or(usize::MAX)
    };
    let first = start_lead_frames(period_frames).max(frames(LEAD_FLOOR));
    first
        .saturating_add(frames(TICK) * 2)
        .min(ring_capacity(sample_rate, 1).saturating_sub(frames(Duration::from_millis(10))))
}

/// The devices cues play on.
pub struct CueDevices {
    /// The audio system.
    pub backend: Box<dyn AudioBackend>,
    /// For devices without a clock of their own (the synthetic ones of the
    /// tests): lets that many frames of time pass on them.
    pub pace: Option<Box<dyn FnMut(usize)>>,
}

/// Makes the devices, on the thread that owns them from then on.
pub type CueDevicesFactory = Box<dyn FnOnce() -> CueDevices + Send>;

enum Command {
    Play(Cue, f32),
    PlayPlugin(PluginSound, f32, StillWanted),
    Stop,
}

/// The output of the interface sounds.
pub struct CueOutput {
    commands: SyncSender<Command>,
    /// How many of them are sounds of plugins.
    of_plugins: Arc<AtomicUsize>,
    /// Set when the output is stopped: the thread looks at it before it
    /// waits, so that a full queue cannot keep the news from it.
    stopped: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl core::fmt::Debug for CueOutput {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CueOutput").finish_non_exhaustive()
    }
}

impl CueOutput {
    /// Starts the thread. No device is opened before the first cue.
    ///
    /// # Errors
    ///
    /// What the system reports when the thread cannot be started.
    pub fn start(devices: CueDevicesFactory) -> std::io::Result<Self> {
        let (commands, queue) = sync_channel(CUE_QUEUE + PLUGIN_SOUND_QUEUE);
        let stopped = Arc::new(AtomicBool::new(false));
        let of_plugins = Arc::new(AtomicUsize::new(0));
        let thread = std::thread::Builder::new()
            .name("parties-cues".to_owned())
            .spawn({
                let (stopped, of_plugins) = (Arc::clone(&stopped), Arc::clone(&of_plugins));
                move || run(devices, &queue, &of_plugins, &stopped)
            })?;
        Ok(Self {
            commands,
            of_plugins,
            stopped,
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Stops the thread and closes the device. Cues asked for afterwards
    /// are not played.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        // Wakes a thread that waits. When the queue is full the thread is
        // not waiting: it sees the flag before it takes the next cue.
        let _ = self.commands.try_send(Command::Stop);
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

impl CueSink for CueOutput {
    fn play(&self, cue: Cue, volume: f32) {
        if let Err(TrySendError::Full(_)) = self.commands.try_send(Command::Play(cue, volume)) {
            tracing::debug!(?cue, "too many cues are waiting: one was dropped");
        }
    }

    fn play_plugin(&self, sound: PluginSound, volume: f32, wanted: StillWanted) {
        let one_more = |waiting: usize| (waiting < PLUGIN_SOUND_QUEUE).then_some(waiting + 1);
        let counted = &self.of_plugins;
        if counted
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, one_more)
            .is_err()
        {
            return;
        }
        let command = Command::PlayPlugin(sound, volume, wanted);
        if self.commands.try_send(command).is_err() {
            counted.fetch_sub(1, Ordering::AcqRel);
        }
    }

    fn stop(&self) {
        Self::stop(self);
    }
}

impl Drop for CueOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

/// An open output device.
struct Open {
    stream: PlaybackStream,
    /// From 48 kHz to the rate of the device, when they differ.
    resampler: Option<Resampler>,
    /// The fill kept in the ring, in frames at the rate of the device.
    target: usize,
    /// Whether the stream was started: only once its ring is filled.
    started: bool,
    /// How often the device had taken sound when that was last looked at,
    /// and since when it is so.
    callbacks: u64,
    callbacks_since: Instant,
    /// How much of the ring's underflow count has been looked at.
    underflow_seen: u64,
    /// When the stream was started, and how many frames of time have been
    /// let pass on a device without a clock since then.
    paced_since: Instant,
    paced: u64,
    /// When the last cue ended, while none plays.
    idle_since: Option<Instant>,
}

/// When a device last did not open.
#[derive(Default)]
struct Unopened(Option<Instant>);

impl Unopened {
    /// Opens a device, and remembers whether that came to nothing.
    fn opens(&mut self, backend: &mut dyn AudioBackend) -> Option<Open> {
        let device = open_device(backend);
        self.0 = device.is_none().then(Instant::now);
        device
    }

    /// Whether a sound of a plugin may try it.
    fn lets_plugins_try(&self, now: Instant) -> bool {
        let rested = |at: Instant| now.saturating_duration_since(at) >= PLUGIN_SOUNDS_REST;
        self.0.is_none_or(rested)
    }
}

/// What the thread works with while a device is open.
struct Mixing {
    player: CuePlayer,
    block: Vec<f32>,
    resampled: Vec<f32>,
    dropouts: DropoutLog,
}

/// The thread of the output.
fn run(
    devices: CueDevicesFactory,
    queue: &Receiver<Command>,
    of_plugins: &AtomicUsize,
    stopped: &AtomicBool,
) {
    let bank = match SoundBank::embedded() {
        Ok(bank) => Arc::new(bank),
        Err(error) => {
            tracing::error!(%error, "the cues could not be decoded: none will play");
            return;
        }
    };
    let mut mixing = Mixing {
        player: CuePlayer::new(bank),
        block: vec![0.0_f32; MAX_FRAMES * 2],
        resampled: vec![0.0_f32; RESAMPLED_FRAMES * 2],
        dropouts: DropoutLog::new(DROPOUT_LOG_INTERVAL),
    };
    let mut devices = devices();
    let mut open: Option<Open> = None;
    let mut unopened = Unopened::default();
    loop {
        if stopped.load(Ordering::Acquire) {
            report_dropouts(mixing.dropouts.flush());
            return;
        }
        let command = if open.is_some() {
            match queue.try_recv() {
                Ok(command) => Some(command),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match queue.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        let is_command = command.is_some();
        match command {
            Some(Command::Stop) => {
                report_dropouts(mixing.dropouts.flush());
                return;
            }
            Some(Command::Play(cue, volume)) => {
                if open.is_none() {
                    open = unopened.opens(&mut *devices.backend);
                }
                if open.is_some() {
                    mixing.player.set_volume(volume);
                    mixing.player.play(cue);
                }
            }
            Some(Command::PlayPlugin(sound, volume, wanted)) => {
                of_plugins.fetch_sub(1, Ordering::AcqRel);
                if open.is_none() && unopened.lets_plugins_try(Instant::now()) && wanted() {
                    open = unopened.opens(&mut *devices.backend);
                }
                // A device may take a second to open.
                if open.is_some() && wanted() {
                    mixing.player.set_volume(volume);
                    mixing.player.play_plugin(sound);
                }
            }
            None => {}
        }
        let Some(device) = &mut open else { continue };
        let now = Instant::now();
        if !serve(device, &mut mixing, now, &mut devices.pace) {
            if !device.started {
                unopened = Unopened(Some(now));
            }
            open = None;
            // The rest of a cue is no answer to what happens later.
            mixing.player.stop_all();
            continue;
        }
        if mixing.player.is_idle() {
            let idle_since = *device.idle_since.get_or_insert(now);
            if now.saturating_duration_since(idle_since) >= LINGER {
                // Dropping the stream closes the device.
                open = None;
                report_dropouts(mixing.dropouts.flush());
                continue;
            }
        } else {
            device.idle_since = None;
        }
        if !is_command {
            std::thread::sleep(TICK);
        }
    }
}

/// Says in the log that the device ran dry.
fn report_dropouts(dropouts: Option<Dropouts>) {
    if let Some(dropouts) = dropouts {
        tracing::warn!(
            dropouts = dropouts.count,
            lost_ms = dropouts.lost_ms(),
            "the output of the interface sounds ran dry: the cues crackled"
        );
    }
}

/// Opens the default output device. It is started once its ring is
/// filled ([`serve`]).
fn open_device(backend: &mut dyn AudioBackend) -> Option<Open> {
    let stream = match backend.open_playback(&DeviceChoice::Default) {
        Ok(stream) => stream,
        Err(error) => {
            tracing::warn!(%error, "no output device for the cues");
            return None;
        }
    };
    let resampler = if stream.sample_rate == SAMPLE_RATE {
        None
    } else {
        let resampler = Resampler::new(SAMPLE_RATE, stream.sample_rate, 2);
        if resampler.is_none() {
            tracing::warn!(
                rate = stream.sample_rate,
                "the output device has a rate the cues cannot be played at"
            );
            return None;
        }
        resampler
    };
    let target = target_frames(stream.sample_rate, stream.period_frames);
    let underflow_seen = stream.samples.stats().underflow();
    Some(Open {
        stream,
        resampler,
        target,
        started: false,
        callbacks: 0,
        callbacks_since: Instant::now(),
        underflow_seen,
        paced_since: Instant::now(),
        paced: 0,
        idle_since: None,
    })
}

/// Lets time pass on a device without a clock, fills the ring to its
/// target, starts the stream the first time, and looks whether it ran dry.
/// Returns `false` when the stream did not start or its device is gone.
fn serve(
    device: &mut Open,
    mixing: &mut Mixing,
    now: Instant,
    pace: &mut Option<Box<dyn FnMut(usize)>>,
) -> bool {
    if device.started
        && let Some(pace) = pace
    {
        // Frames are counted from the start, so that rounding never adds
        // up.
        let elapsed = now.saturating_duration_since(device.paced_since);
        let due =
            u64::try_from(elapsed.as_micros() * u128::from(device.stream.sample_rate) / 1_000_000)
                .unwrap_or(u64::MAX);
        let frames = due.saturating_sub(device.paced);
        device.paced = due;
        pace(usize::try_from(frames).unwrap_or(usize::MAX));
    }
    top_up(device, mixing);
    if !device.started {
        if let Err(error) = device.stream.stream.start() {
            tracing::warn!(%error, "the output device for the cues did not start");
            return false;
        }
        device.started = true;
        device.paced_since = now;
        // The start may have taken a while, and that is not the device's silence.
        device.callbacks_since = Instant::now();
    }
    if is_gone(device, now) {
        tracing::warn!("the output device of the interface sounds is gone");
        return false;
    }
    // The ring counts samples of two channels at the rate of the device.
    let underflow = device.stream.samples.stats().underflow();
    let missed = underflow.saturating_sub(device.underflow_seen) / 2;
    device.underflow_seen = underflow;
    if missed > 0 {
        mixing.dropouts.add(Dropouts {
            count: 1,
            frames: missed * u64::from(SAMPLE_RATE) / u64::from(device.stream.sample_rate.max(1)),
        });
        report_dropouts(mixing.dropouts.due(now));
    }
    true
}

/// Whether the device plays no more. Not every system says so for a stream
/// whose device went, and nobody lists the devices for this thread. A stream
/// that is [`StreamStatus::Invalidated`] goes on, on Windows and macOS: the
/// default device is another, or its rate changed. Windows gives the same
/// status to a stream that ends, with `AUDCLNT_E_RESOURCES_INVALIDATED`; that
/// one is left to [`STALLED`], since it calls back no more.
fn is_gone(device: &mut Open, now: Instant) -> bool {
    let health = device.stream.stream.health();
    let callbacks = health.callbacks();
    if callbacks != device.callbacks {
        device.callbacks = callbacks;
        // `now` may be from before the start.
        device.callbacks_since = device.callbacks_since.max(now);
    }
    matches!(health.status(), StreamStatus::Lost | StreamStatus::Failed)
        || now.saturating_duration_since(device.callbacks_since) >= STALLED
}

/// Mixes what the ring lacks of its target and writes it.
fn top_up(device: &mut Open, mixing: &mut Mixing) {
    let queued = device.stream.samples.queued() / 2;
    let missing = device.target.saturating_sub(queued);
    if missing == 0 {
        return;
    }
    // At 48 kHz: what makes `missing` frames at the rate of the device.
    let rate = device.stream.sample_rate.max(1) as usize;
    let frames = (missing * SAMPLE_RATE as usize)
        .div_ceil(rate)
        .min(MAX_FRAMES);
    let block = &mut mixing.block[..frames * 2];
    block.fill(0.0);
    mixing.player.mix_into(block, 2);
    for sample in block.iter_mut() {
        // Several cues at +6 dB may pass full scale: the player leaves
        // limiting to whoever owns the output.
        *sample = sample.clamp(-1.0, 1.0);
    }
    match &mut device.resampler {
        None => {
            // The ring has room: the target is below its size.
            device.stream.samples.write(block);
        }
        Some(resampler) => {
            let mut input = &block[..];
            // Bounded: each turn consumes input or produces output, and
            // both are finite.
            loop {
                let (consumed, produced) = resampler.process(input, &mut mixing.resampled);
                input = &input[consumed * 2..];
                device
                    .stream
                    .samples
                    .write(&mixing.resampled[..produced * 2]);
                if consumed == 0 && produced == 0 {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
