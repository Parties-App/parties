//! What the state says of a phone that hears a voice room.

use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use parties_audio::device::call::CallDeviceKind;
use parties_audio::device::virtual_device::VirtualBackend;
use parties_audio::device::{
    AudioBackend, CaptureStream, DEVICE_POLL_INTERVAL_MS, DeviceChoice, DeviceError, DeviceId,
    DeviceInfo, DeviceList, Direction, News, PlaybackStream,
};
use parties_store::settings::VoiceSettings;

use super::super::super::host::AudioHost;
use super::super::super::service::{AudioService, Wish, lock};
use super::super::super::stay::LoudFor;
use super::super::super::{AudioState, DeviceProblem};
use super::super::tests::until;
use super::TO_ARRIVE;
use crate::engine::SessionId;
use crate::voice::microphone::Press;

/// The devices of a phone, whose system sends the sound where it wants to.
#[derive(Clone)]
struct Phone {
    devices: VirtualBackend,
    system: Arc<Mutex<System>>,
}

#[derive(Default)]
struct System {
    used: Option<DeviceId>,
    chosen: Option<DeviceId>,
    /// Where the system leaves the sound, whatever is opened.
    kept: Option<DeviceId>,
    /// What does not open: this device, or none at all.
    refused: Option<DeviceId>,
    refuses_all: bool,
    /// How often playback was to open, and how often it was listed.
    tries: u32,
    lists: u32,
    /// Something was said of the route since somebody asked.
    route_moved: bool,
}

impl Phone {
    fn new() -> Self {
        let phone = Self {
            devices: VirtualBackend::null(),
            system: Arc::default(),
        };
        phone.has_connected(None);
        phone
    }

    /// The devices are its own two and this one, which is the default.
    fn has_connected(&self, headset: Option<&str>) {
        self.has_beside_its_own(headset, headset.unwrap_or("ear"));
    }

    fn has_beside_its_own(&self, headset: Option<&str>, default: &str) {
        let of_kind = |id: &str, kind| DeviceInfo::new(id, id).of_kind(kind);
        let mut devices = vec![
            of_kind("ear", CallDeviceKind::Earpiece),
            of_kind("speaker", CallDeviceKind::Speaker),
        ];
        devices.extend(headset.map(|id| of_kind(id, CallDeviceKind::Bluetooth)));
        let default = Some(DeviceId::new(default));
        let list = DeviceList { devices, default };
        self.devices.set_devices(Direction::Playback, list);
    }

    fn with_system<T>(&self, work: impl FnOnce(&mut System) -> T) -> T {
        work(&mut self.system.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The system sends the sound elsewhere, for the user or by itself. Then it
    /// stays there, also when the devices open again: they do on a machine that
    /// leaves the worker no time.
    fn sends_the_sound_to(&self, id: &str, chosen_by_the_user: bool) {
        self.with_system(|system| {
            system.used = Some(DeviceId::new(id));
            system.chosen = system.used.clone().filter(|_| chosen_by_the_user);
            system.kept = system.used.clone().filter(|_| !chosen_by_the_user);
        });
    }

    fn opened(&self) -> u32 {
        self.devices.opened(Direction::Playback)
    }
}

impl AudioBackend for Phone {
    fn devices(&self, direction: Direction) -> Result<DeviceList, DeviceError> {
        if direction == Direction::Playback {
            self.with_system(|system| system.lists += 1);
        }
        self.devices.devices(direction)
    }

    fn open_capture(&mut self, choice: &DeviceChoice) -> Result<CaptureStream, DeviceError> {
        self.devices.open_capture(choice)
    }

    fn open_playback(&mut self, choice: &DeviceChoice) -> Result<PlaybackStream, DeviceError> {
        // Each try orders the route, and the system says so, as iOS does.
        let is_refused = self.with_system(|system| {
            system.tries += 1;
            system.route_moved = true;
            system.refuses_all
                || matches!(choice, DeviceChoice::Specific(id) if system.refused.as_ref() == Some(id))
        });
        if is_refused {
            return Err(DeviceError::Interrupted);
        }
        let opened = self.devices.open_playback(choice)?;
        let device = opened.stream.device().id.clone();
        self.with_system(|system| system.used = Some(system.kept.clone().unwrap_or(device)));
        Ok(opened)
    }

    fn used(&self) -> Option<DeviceId> {
        self.with_system(|system| system.used.clone())
    }

    fn chosen_elsewhere(&self) -> Option<DeviceId> {
        self.with_system(|system| system.chosen.take())
    }

    fn news(&self) -> Option<News> {
        let moved = self.with_system(|system| core::mem::take(&mut system.route_moved));
        moved.then_some(News::OfTheRoute)
    }
}

/// A user in a voice room, with this phone.
fn in_a_room(phone: &Phone) -> AudioService {
    in_a_room_with(phone, &VoiceSettings::default())
}

fn in_a_room_with(phone: &Phone, saved: &VoiceSettings) -> AudioService {
    let of_the_service = phone.clone();
    let service = AudioService::new(saved, Box::new(move || AudioHost::devices(of_the_service)));
    service.entered((SessionId(1), 10), Press::default());
    service.set_monitoring(true);
    until(&service, uses("ear"));
    service
}

fn uses(id: &str) -> impl Fn(&AudioState) -> bool {
    let id = DeviceId::new(id);
    move |state| state.output.used.as_ref() == Some(&id)
}

fn choose(service: &AudioService, id: &str) {
    service.tell_the_stay(|stay| stay.choose(DeviceId::new(id)));
}

#[test]
fn a_device_chosen_for_the_stay_is_used_and_not_what_is_saved() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    choose(&service, "speaker");
    let state = until(&service, uses("speaker"));
    let kinds: Vec<_> = state
        .output
        .devices
        .iter()
        .map(|known| known.kind)
        .collect();
    let own_two = [CallDeviceKind::Earpiece, CallDeviceKind::Speaker].map(Some);
    assert_eq!(kinds, own_two);
    // The choice of the settings is what it was, and nothing waits to be
    // saved.
    assert_eq!(state.output.choice, DeviceChoice::Default);
    assert_eq!(state.output.problem, None);
    assert!(!service.begin_write());

    service.left(SessionId(1));
    until(&service, uses("ear"));
}

#[test]
fn a_headset_that_comes_and_goes_moves_the_sound_without_a_problem() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    choose(&service, "speaker");
    until(&service, uses("speaker"));
    phone.has_connected(Some("headset"));
    until(&service, uses("headset"));
    phone.has_connected(None);
    let state = until(&service, uses("ear"));
    // It was in use by default: nobody is told that something is missing.
    assert_eq!(state.output.problem, None);

    // The same for one that was chosen by hand.
    phone.has_connected(Some("headset"));
    until(&service, uses("headset"));
    choose(&service, "ear");
    until(&service, uses("ear"));
    choose(&service, "headset");
    until(&service, uses("headset"));
    phone.has_connected(None);
    let state = until(&service, uses("ear"));
    assert_eq!(state.output.problem, None);
}

#[test]
fn what_is_in_use_already_is_chosen_without_a_gap() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    let opened = phone.opened();
    choose(&service, "ear");
    // The worker saw the choice before it lists the microphones a second time.
    for count in [2, 3] {
        let microphones = (0..count).map(|n| DeviceInfo::new(n.to_string(), "Microphone"));
        let list = DeviceList {
            devices: microphones.collect(),
            default: Some(DeviceId::new("0")),
        };
        phone.devices.set_devices(Direction::Capture, list);
        until(&service, |state| state.input.devices.len() == count);
    }
    assert_eq!(phone.opened(), opened);
}

#[test]
fn the_state_follows_a_system_that_moves_the_sound() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    phone.sends_the_sound_to("speaker", false);
    let state = until(&service, uses("speaker"));
    assert_eq!(state.output.devices.len(), 2);
    // Without devices that run there is nothing it goes to.
    service.set_monitoring(false);
    until(&service, |state| state.output.used.is_none());
}

#[test]
fn where_the_system_sends_the_sound_is_shown_at_once() {
    const TIMES: u32 = 10;
    let phone = Phone::new();
    let service = in_a_room(&phone);
    let began = Instant::now();
    for time in 0..TIMES {
        let id = ["speaker", "ear"][time as usize % 2];
        phone.sends_the_sound_to(id, false);
        phone.with_system(|system| system.route_moved = true);
        until(&service, uses(id));
    }
    // The polls of each second alone would show one of them a second.
    let of_the_polls = Duration::from_millis(DEVICE_POLL_INTERVAL_MS) * TIMES;
    let took = began.elapsed();
    assert!(took < of_the_polls / 2, "it took {took:?}");
}

#[test]
fn a_choice_in_a_view_of_the_system_is_one_for_the_stay() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    let opened = phone.opened();
    phone.sends_the_sound_to("speaker", true);
    until(&service, uses("speaker"));
    assert_eq!(phone.opened(), opened, "it is there already");

    // The devices open again: there, and not at the default.
    service.set_monitoring(false);
    until(&service, |state| state.output.used.is_none());
    service.set_monitoring(true);
    until(&service, uses("speaker"));
    service.left(SessionId(1));
    until(&service, uses("ear"));
}

#[test]
fn a_phone_asks_for_no_saved_device() {
    let phone = Phone::new();
    let saved = VoiceSettings {
        output_device: Some("speaker".to_owned()),
        ..VoiceSettings::default()
    };
    let service = in_a_room_with(&phone, &saved);
    // A headset always takes the sound, and leaves it at the ear.
    phone.has_connected(Some("headset"));
    until(&service, uses("headset"));
    phone.has_connected(None);
    until(&service, uses("ear"));
}

#[test]
fn word_of_the_route_does_not_bring_the_next_try_forward() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    phone.with_system(|system| system.refuses_all = true);
    let began = Instant::now();
    choose(&service, "speaker");
    let interrupted = Some(DeviceProblem::Unavailable(DeviceError::Interrupted));
    until(&service, |state| state.output.problem == interrupted);
    // The system says more of the route all the while.
    let before = phone.with_system(|system| system.lists);
    let deadline = Instant::now() + Duration::from_millis(2_500);
    while Instant::now() < deadline {
        phone.with_system(|system| system.route_moved = true);
        std::thread::sleep(Duration::from_millis(10));
    }
    let (tries, lists) = phone.with_system(|system| (system.tries, system.lists - before));
    // The first that opened, and each second the device and the one that would
    // stand in for it.
    let seconds = began.elapsed().as_secs() as u32 + 1;
    assert!(tries <= 1 + 2 * (seconds + 1), "{tries} tries");
    // Each word is looked at, and not only what a second brings.
    assert!(lists > 4 * seconds, "{lists} lists");

    // What waits is open again within a second.
    phone.with_system(|system| system.refuses_all = false);
    until(&service, uses("speaker"));
}

#[test]
fn what_stood_in_for_a_device_is_no_problem_once_it_is_chosen() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    phone.with_system(|system| system.refused = Some(DeviceId::new("speaker")));
    let fell_back = |state: &AudioState| matches!(&state.output.problem, Some(DeviceProblem::FellBack { wanted, .. }) if wanted == "speaker");
    // Each time it fails it is told anew.
    for _ in 0..2 {
        choose(&service, "speaker");
        until(&service, fell_back);
        choose(&service, "ear");
        let state = until(&service, |state| state.output.problem.is_none());
        assert_eq!(state.output.used, Some(DeviceId::new("ear")));
    }
}

#[test]
fn a_stream_is_loud_when_the_headset_that_was_chosen_did_not_open() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    phone.with_system(|system| system.refused = Some(DeviceId::new("headset")));
    phone.has_beside_its_own(Some("headset"), "ear");
    until(&service, |state| state.output.devices.len() == 3);
    choose(&service, "headset");
    until(&service, |state| state.output.problem.is_some());
    service.tell_the_stay(|stay| stay.begins(LoudFor::Stream));
    until(&service, uses("speaker"));
}

#[test]
fn a_headset_has_its_time_to_take_the_sound_before_a_stream_is_loud() {
    let phone = Phone::new();
    let service = in_a_room(&phone);
    phone.has_connected(Some("headset"));
    until(&service, uses("headset"));
    // The system has the sound at the ear, and leaves it there.
    phone.sends_the_sound_to("ear", false);
    until(&service, uses("ear"));
    let heard_at = |service: &AudioService| {
        service.tell_the_stay(|stay| stay.begins(LoudFor::Stream));
        let wanted = lock(&service.inner.wanted);
        wanted.stay.wish().cloned()
    };
    assert_eq!(heard_at(&service), None, "it may be on its way");
    let deadline = Instant::now() + 3 * TO_ARRIVE;
    while heard_at(&service) != Some(Wish::Device(DeviceId::new("speaker"))) {
        assert!(Instant::now() < deadline, "it insists");
        std::thread::sleep(Duration::from_millis(50));
    }
}
