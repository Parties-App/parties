//! The sounds of plugins on the output of the cues.

use std::sync::atomic::{AtomicBool, AtomicU32};

use parties_audio::constants::volume_position_to_gain;
use parties_audio::device::{
    AudioStream, CaptureStream, DeviceError, DeviceInfo, DeviceList, StreamHealth,
};

use super::*;

/// Ten seconds of the value, at most.
fn sound(samples: usize, value: i16) -> PluginSound {
    PluginSound::from_pcm(&value.to_le_bytes().repeat(samples))
}

fn always() -> StillWanted {
    Box::new(|| true)
}

/// A device that nothing takes from, so that the thread stands and all that is
/// asked for waits. It goes on with what comes of this.
fn held() -> (CueOutput, std::sync::mpsc::Sender<()>, VirtualBackend) {
    let (go, goes) = std::sync::mpsc::channel();
    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let devices = backend.clone();
    let output = CueOutput::start(Box::new(move || {
        let _ = goes.recv();
        let clock = devices.clone();
        CueDevices {
            backend: Box::new(devices),
            pace: Some(Box::new(move |frames| clock.advance(frames))),
        }
    }));
    (output.expect("a thread"), go, backend)
}

/// All that is played until the device is closed again.
fn all_of(backend: &VirtualBackend, is_over: impl Fn() -> bool) -> Vec<f32> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut played = Vec::new();
    while Instant::now() < deadline && !is_over() {
        std::thread::sleep(Duration::from_millis(5));
        played.extend(backend.take_played());
    }
    assert!(is_over(), "in time");
    played.extend(backend.take_played());
    played
}

/// What is wrong with the speakers, until it is over.
#[derive(Clone, Copy, Debug)]
enum Fault {
    DoNotOpen,
    DoNotStart,
}

/// Speakers that do not work at first, and count how often they are asked.
#[derive(Clone)]
struct Faulty {
    speakers: VirtualBackend,
    fault: Fault,
    works: Arc<AtomicBool>,
    tries: Arc<AtomicU32>,
}

impl Faulty {
    fn new(fault: Fault) -> Self {
        Self {
            speakers: VirtualBackend::null(),
            fault,
            works: Arc::default(),
            tries: Arc::default(),
        }
    }
}

impl AudioBackend for Faulty {
    fn devices(&self, direction: Direction) -> Result<DeviceList, DeviceError> {
        self.speakers.devices(direction)
    }
    fn open_capture(&mut self, choice: &DeviceChoice) -> Result<CaptureStream, DeviceError> {
        self.speakers.open_capture(choice)
    }
    fn open_playback(&mut self, choice: &DeviceChoice) -> Result<PlaybackStream, DeviceError> {
        self.tries.fetch_add(1, Ordering::AcqRel);
        let opened = self.speakers.open_playback(choice)?;
        match self.fault {
            _ if self.works.load(Ordering::Acquire) => Ok(opened),
            Fault::DoNotOpen => Err(DeviceError::NoDevice(Direction::Playback)),
            Fault::DoNotStart => Ok(PlaybackStream {
                stream: Box::new(Unstarted(opened.stream)),
                ..opened
            }),
        }
    }
}

/// A stream that is open and does not start.
struct Unstarted(Box<dyn AudioStream>);

impl AudioStream for Unstarted {
    fn device(&self) -> &DeviceInfo {
        self.0.device()
    }
    fn start(&mut self) -> Result<(), DeviceError> {
        Err(DeviceError::NoDevice(Direction::Playback))
    }
    fn stop(&mut self) -> Result<(), DeviceError> {
        self.0.stop()
    }
    fn health(&self) -> &Arc<StreamHealth> {
        self.0.health()
    }
}

/// Each of them would try the device again and write a warning.
#[test]
fn where_no_device_works_only_a_cue_tries_it_again_at_once() {
    for fault in [Fault::DoNotOpen, Fault::DoNotStart] {
        let faulty = Faulty::new(fault);
        faulty.speakers.record_playback(true);
        let (backend, clock) = (faulty.clone(), faulty.speakers.clone());
        let output = CueOutput::start(Box::new(move || CueDevices {
            backend: Box::new(backend),
            pace: Some(Box::new(move |frames| clock.advance(frames))),
        }))
        .expect("a thread");
        for _ in 0..PLUGIN_SOUND_QUEUE {
            output.play_plugin(sound(9_600, 3_000), 1.0, always());
        }
        // The last of them is taken, so the thread is done with all before it.
        let deadline = Instant::now() + Duration::from_secs(10);
        while output.of_plugins.load(Ordering::Acquire) > 0 {
            assert!(Instant::now() < deadline, "{fault:?}: in time");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(faulty.tries.load(Ordering::Acquire), 1, "{fault:?}");
        faulty.works.store(true, Ordering::Release);
        output.play(Cue::Mentioned, 1.0);
        let level = heard(&faulty.speakers);
        assert!(level >= 0.01, "{fault:?}: the mention is heard");
        assert_eq!(faulty.tries.load(Ordering::Acquire), 2, "{fault:?}");
        output.stop();
    }
}

#[test]
fn sounds_of_plugins_try_a_device_again_after_a_while() {
    let mut faulty = Faulty::new(Fault::DoNotOpen);
    let mut unopened = Unopened::default();
    assert!(unopened.lets_plugins_try(Instant::now()));
    assert!(unopened.opens(&mut faulty).is_none());
    let (at, short) = (Instant::now(), Duration::from_secs(1));
    assert!(!unopened.lets_plugins_try(at + PLUGIN_SOUNDS_REST - short));
    assert!(unopened.lets_plugins_try(at + PLUGIN_SOUNDS_REST));
    // Nor do they wait once one is open.
    faulty.works.store(true, Ordering::Release);
    assert!(unopened.opens(&mut faulty).is_some());
    assert!(unopened.lets_plugins_try(at));
}

/// It goes the way of the cues, to the speakers of this computer, at the volume it
/// is given.
#[test]
fn a_sound_of_a_plugin_is_heard_at_the_volume_of_the_cues() {
    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let output = output(&backend);
    output.play_plugin(sound(9_600, 3_000), 0.5, always());
    let level = heard(&backend);
    let expected = 3_000.0 / 32_768.0 * volume_position_to_gain(0.5);
    assert!((level - expected).abs() < 1e-5, "{level} {expected}");
    assert_eq!(backend.opened(Direction::Playback), 1);
    output.stop();
    output.play_plugin(sound(9_600, 3_000), 1.0, always());
    assert_eq!(backend.opened(Direction::Playback), 1);
}

/// The page is closed while the sound waits, or while the device opens.
#[test]
fn a_sound_nobody_wants_any_more_does_not_begin() {
    let (output, go, backend) = held();
    output.play_plugin(sound(9_600, 3_000), 1.0, Box::new(|| false));
    let asked = Arc::new(AtomicU32::new(0));
    let counts = Arc::clone(&asked);
    // It is wanted until the device is there.
    let once = move || counts.fetch_add(1, Ordering::AcqRel) == 0;
    output.play_plugin(sound(9_600, 3_000), 1.0, Box::new(once));
    go.send(()).expect("the thread");
    let played = all_of(&backend, || asked.load(Ordering::Acquire) == 2);
    assert!(played.iter().all(|sample| *sample == 0.0));
    std::thread::sleep(Duration::from_millis(100));
    let after = backend.take_played();
    assert!(after.iter().all(|sample| *sample == 0.0));
    output.stop();
    // The first did not even open one.
    assert_eq!(backend.opened(Direction::Playback), 1);
}

/// However many a page asks for, each cue there is room for without them is heard.
#[test]
fn sounds_of_plugins_take_no_place_of_a_cue() {
    let (output, go, backend) = held();
    let asked = Arc::new(AtomicU32::new(0));
    for _ in 0..100 {
        let asked = Arc::clone(&asked);
        let wanted = move || {
            asked.fetch_add(1, Ordering::AcqRel);
            false
        };
        output.play_plugin(sound(10, 3_000), 1.0, Box::new(wanted));
    }
    for _ in 1..CUE_QUEUE {
        output.play(Cue::UserJoined, 0.0);
    }
    // The last that has a place, and the only one that is not silent.
    output.play(Cue::Mentioned, 1.0);
    go.send(()).expect("the thread");
    assert!(heard(&backend) >= 0.01, "the mention is heard");
    assert_eq!(asked.load(Ordering::Acquire) as usize, PLUGIN_SOUND_QUEUE);
    // They have their places again.
    output.play_plugin(sound(10, 3_000), 1.0, always());
    let free = || output.of_plugins.load(Ordering::Acquire) == 0;
    all_of(&backend, free);
    output.stop();
}
