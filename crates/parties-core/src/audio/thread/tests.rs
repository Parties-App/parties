//! What the audio thread says while somebody chooses a device, and while
//! something more important has the sound of a phone; and when it takes the
//! audio worker for gone.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::time::Duration;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use parties_audio::device::virtual_device::VirtualBackend;
use parties_audio::device::{
    AudioBackend, CaptureStream, DeviceChoice, DeviceError, DeviceId, DeviceInfo, DeviceList,
    Direction, News, PlaybackStream, StreamStatus,
};
use parties_audio::worker::{WorkerConfig, WorkerCore};
use parties_proto::ids::TrackId;
use parties_store::settings::VoiceSettings;

use super::super::host::AudioHost;
use super::super::service::{AudioService, Wish, lock};
use super::super::{AudioFault, AudioState, DeviceProblem};
use super::{Control, WorkerSlot};

/// How long a step may take.
const STEP: Duration = Duration::from_secs(10);

/// Devices whose list of the microphones is read until the test lets
/// it go on.
struct SlowList {
    devices: VirtualBackend,
    reading: mpsc::Sender<()>,
    go_on: mpsc::Receiver<()>,
}

impl AudioBackend for SlowList {
    fn devices(&self, direction: Direction) -> Result<DeviceList, DeviceError> {
        if direction == Direction::Capture && self.reading.send(()).is_ok() {
            // An error means that the test is over.
            let _ = self.go_on.recv_timeout(STEP);
        }
        self.devices.devices(direction)
    }

    fn open_capture(&mut self, choice: &DeviceChoice) -> Result<CaptureStream, DeviceError> {
        self.devices.open_capture(choice)
    }

    fn open_playback(&mut self, choice: &DeviceChoice) -> Result<PlaybackStream, DeviceError> {
        self.devices.open_playback(choice)
    }
}

#[test]
fn a_device_chosen_while_the_list_is_read_stays_chosen() {
    let devices = VirtualBackend::null();
    let headset = DeviceId::new("headset");
    devices.set_devices(
        Direction::Capture,
        DeviceList {
            devices: vec![
                DeviceInfo::new("desk", "Desk microphone"),
                DeviceInfo::new("headset", "Headset"),
            ],
            default: Some(DeviceId::new("desk")),
        },
    );
    let (reading, list_is_read) = mpsc::channel();
    let (let_go_on, go_on) = mpsc::channel();
    let service = AudioService::new(
        &VoiceSettings::default(),
        Box::new(move || {
            AudioHost::devices(SlowList {
                devices,
                reading,
                go_on,
            })
        }),
    );

    service.refresh_devices();
    list_is_read.recv_timeout(STEP).expect("the list is read");
    service.set_device(Direction::Capture, Wish::Device(headset.clone()));
    let_go_on.send(()).expect("the audio thread waits");

    let state = until(&service, |state| state.input.devices.len() == 2);
    assert_eq!(state.input.choice, DeviceChoice::Specific(headset));
}

#[test]
fn an_interrupted_device_opens_again_by_itself() {
    let devices = VirtualBackend::null();
    let of_the_service = devices.clone();
    let service = AudioService::new(
        &VoiceSettings::default(),
        Box::new(move || AudioHost::devices(of_the_service)),
    );
    service.set_monitoring(true);
    until(&service, |state| state.input.active.is_some());

    // The system breaks the stream, and refuses the next.
    devices.withhold_microphone(Some(DeviceError::Interrupted));
    devices.set_stream_status(Direction::Capture, StreamStatus::Invalidated);
    let state = until(&service, |state| state.input.active.is_none());
    assert_eq!(
        state.input.problem,
        Some(DeviceProblem::Unavailable(DeviceError::Interrupted))
    );

    // Nobody chooses anything, and no device came or went.
    devices.withhold_microphone(None);
    let state = until(&service, |state| state.input.active.is_some());
    assert_eq!(state.input.problem, None);
}

/// Devices whose system says something all the time, once it began.
struct Talkative {
    devices: VirtualBackend,
    talks: Arc<AtomicBool>,
    /// How often the microphones were listed.
    lists: Arc<AtomicU32>,
}

impl AudioBackend for Talkative {
    fn devices(&self, direction: Direction) -> Result<DeviceList, DeviceError> {
        if direction == Direction::Capture {
            self.lists.fetch_add(1, Ordering::Relaxed);
        }
        self.devices.devices(direction)
    }

    fn open_capture(&mut self, choice: &DeviceChoice) -> Result<CaptureStream, DeviceError> {
        self.devices.open_capture(choice)
    }

    fn open_playback(&mut self, choice: &DeviceChoice) -> Result<PlaybackStream, DeviceError> {
        self.devices.open_playback(choice)
    }

    fn news(&self) -> Option<News> {
        let talks = self.talks.load(Ordering::Relaxed);
        talks.then_some(News::OfTheSound)
    }
}

#[test]
fn news_of_the_system_does_not_wait_for_the_next_poll() {
    let devices = VirtualBackend::null();
    devices.withhold_microphone(Some(DeviceError::Awaited));
    let (talks, lists) = (Arc::default(), Arc::default());
    let of_the_service = Talkative {
        devices: devices.clone(),
        talks: Arc::clone(&talks),
        lists: Arc::clone(&lists),
    };
    let service = AudioService::new(
        &VoiceSettings::default(),
        Box::new(move || AudioHost::devices(of_the_service)),
    );
    service.set_monitoring(true);
    let awaited = Some(DeviceProblem::Unavailable(DeviceError::Awaited));
    until(&service, |state| state.input.problem == awaited);

    devices.withhold_microphone(None);
    talks.store(true, Ordering::Relaxed);
    until(&service, |state| state.input.active.is_some());
    // As many polls would take longer than a step may.
    let enough = lists.load(Ordering::Relaxed) + 2 * STEP.as_secs() as u32;
    let state = until(&service, |_| lists.load(Ordering::Relaxed) >= enough);
    // The worker had no time for a step between two of them, and is no less
    // alive for it.
    assert_eq!(state.fault, None);
    assert!(state.running);
}

/// The audio thread's own part without the thread, on devices without
/// sound: the input meter is on, so a round starts the worker.
fn metered() -> Control {
    let service = AudioService::new(&VoiceSettings::default(), Box::new(AudioHost::silent));
    lock(&service.inner.wanted).monitoring = true;
    Control::new(Arc::clone(&service.inner), AudioHost::silent())
}

#[test]
fn a_worker_that_is_late_with_its_steps_is_left_alone() {
    let mut control = metered();
    control.reconcile();
    assert!(control.running);

    // The worker sleeps for 2 ms after each step: between most of these
    // looks it makes none, however fast the machine is.
    for look in 1..=1_000 {
        control.check_worker();
        assert!(
            control.running,
            "look {look}: a worker that lives was stopped"
        );
    }
    assert_eq!(control.inner.state.borrow().fault, None);
}

#[test]
fn a_worker_that_panicked_is_started_anew() {
    let mut control = metered();
    let (core, handles) = WorkerCore::new(WorkerConfig {
        echo: Box::new(|| panic!("the worker of this test ends here")),
        ..WorkerConfig::new(TrackId(0))
    })
    .expect("the worker");
    control
        .inner
        .io
        .install(Some(handles.incoming), Some(handles.outgoing));
    control.commands = Some(handles.commands);
    control.events = Some(handles.events);
    control.meter = Some(handles.shared);
    control.worker = WorkerSlot::Parked(Box::new(core));
    // Told to the worker by the first round: it panics in that step.
    lock(&control.inner.wanted).settings.echo_cancellation = true;
    control.reconcile();
    assert!(control.running);

    let deadline = Instant::now() + STEP;
    while control.running {
        assert!(Instant::now() < deadline, "the worker was never missed");
        control.tick();
        std::thread::sleep(control.tick);
    }
    let state = Arc::clone(&control.inner.state.borrow());
    assert_eq!(state.fault, Some(AudioFault::WorkerLost));
    assert!(!state.running);

    control.reconcile();
    let state = Arc::clone(&control.inner.state.borrow());
    assert_eq!(state.fault, None);
    assert!(state.running);
    let meter = Arc::clone(control.meter.as_ref().expect("a worker"));
    let before = meter.steps();
    let deadline = Instant::now() + STEP;
    while meter.steps() == before {
        assert!(Instant::now() < deadline, "the new worker makes no step");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The state of the service once it is as `wanted`.
pub(super) fn until(
    service: &AudioService,
    wanted: impl Fn(&AudioState) -> bool,
) -> Arc<AudioState> {
    let deadline = Instant::now() + STEP;
    loop {
        let state = Arc::clone(&service.state().borrow());
        if wanted(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "it never came: {state:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}
