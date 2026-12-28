//! Where the server puts a stream: on the device asked for, on a filter in
//! front of it, on something else, or nowhere because the device went.

use super::fake_server::{FakeServer, Upset, sink, source};
use super::{a_desk, until};
use crate::device::manager::{DeviceManager, DeviceNotice, Switch};
use crate::device::pulse_backend::PulseBackend;
use crate::device::{
    AudioBackend, AudioStream, DeviceChoice, DeviceError, DeviceInfo, Direction, StreamStatus,
};

const BOTH: [Direction; 2] = [Direction::Capture, Direction::Playback];

/// The filter in front of the microphone or of the speakers.
const FILTER: u32 = 5;

/// A desk with its microphone and its speakers, and a filter for each while
/// `is_filtered`.
fn set_devices(server: &FakeServer, is_filtered: bool) {
    let mut sinks = vec![sink(1, "desk", "Desk Speakers")];
    let mut monitor = source(9, "desk.monitor", "Monitor of Desk Speakers");
    monitor.monitor_of_sink_index = Some(1);
    let mut sources = vec![monitor, source(2, "mic", "Desk Microphone")];
    if is_filtered {
        sinks.push(sink(FILTER, "desk_fx", "Equalizer"));
        sources.push(source(FILTER, "mic_fx", "Noise Filter"));
    }
    server.set_sinks(sinks, "desk");
    server.set_sources(sources, "mic");
}

fn device(direction: Direction) -> DeviceInfo {
    match direction {
        Direction::Capture => DeviceInfo::new("mic", "Desk Microphone"),
        Direction::Playback => DeviceInfo::new("desk", "Desk Speakers"),
    }
}

/// Opens the device by its name.
fn open(
    backend: &mut PulseBackend,
    direction: Direction,
) -> Result<Box<dyn AudioStream>, DeviceError> {
    let choice = DeviceChoice::Specific(device(direction).id);
    match direction {
        Direction::Capture => backend.open_capture(&choice).map(|opened| opened.stream),
        Direction::Playback => backend.open_playback(&choice).map(|opened| opened.stream),
    }
}

/// The state of a stream after the devices were listed.
fn look(backend: &PulseBackend, direction: Direction, stream: &dyn AudioStream) -> StreamStatus {
    backend.devices(direction).unwrap();
    stream.health().status()
}

#[test]
fn a_filter_in_front_of_a_device_is_as_good_as_the_device() {
    for direction in BOTH {
        let server = FakeServer::start();
        set_devices(&server, true);
        server.prefer(FILTER);
        let mut backend = PulseBackend::at(Some(server.path()));
        let stream = open(&mut backend, direction).unwrap();
        assert_eq!(server.asked().len(), 1, "one stream is enough");
        // To the user it is the device they chose.
        assert_eq!(*stream.device(), device(direction));
        assert_eq!(look(&backend, direction, &*stream), StreamStatus::Ok);

        // The filter is switched off, and the stream was on it.
        set_devices(&server, false);
        assert_eq!(look(&backend, direction, &*stream), StreamStatus::Lost);
    }
}

#[test]
fn a_filter_without_its_device_is_nothing() {
    let server = FakeServer::start();
    set_devices(&server, true);
    server.prefer(FILTER);
    let mut backend = PulseBackend::at(Some(server.path()));
    let microphone = open(&mut backend, Direction::Capture).unwrap();
    server.set_sources(vec![source(FILTER, "mic_fx", "Noise Filter")], "mic_fx");
    let status = look(&backend, Direction::Capture, &*microphone);
    assert_eq!(status, StreamStatus::Lost);
}

#[test]
fn what_is_no_device_to_the_user_is_refused_whatever_put_the_stream_there() {
    // The monitor of the speakers, and something that is in no list.
    for elsewhere in [9, 77] {
        let server = FakeServer::start();
        set_devices(&server, true);
        server.prefer(elsewhere);
        let mut backend = PulseBackend::at(Some(server.path()));
        for direction in BOTH {
            let error = open(&mut backend, direction).err();
            let named = |why: &String| why.contains("did not put the stream on Desk");
            assert!(
                matches!(&error, Some(DeviceError::Backend(why)) if named(why)),
                "{direction:?} on {elsewhere}: {error:?}"
            );
        }
        // No stream is left there: what stays is the connection of the lists.
        until("all are gone", || server.connections() == 1);
    }
}

#[test]
fn a_device_that_goes_and_comes_back_meanwhile_is_opened() {
    for upset in [Upset::BackInTime, Upset::BackTooLate] {
        for direction in BOTH {
            let server = a_desk();
            server.upset(&[upset]);
            let mut backend = PulseBackend::at(Some(server.path()));
            let stream = open(&mut backend, direction).unwrap();
            assert_eq!(server.asked().len(), 2, "{upset:?}");
            assert_eq!(look(&backend, direction, &*stream), StreamStatus::Ok);
            until("the first is gone", || server.connections() == 2);
        }
    }
}

/// Who watches the devices compares names. For them nothing happened here, so
/// the stream has to say it.
#[test]
fn a_device_that_keeps_going_is_noticed_by_who_watches() {
    let twice = [Upset::BackTooLate; 2];
    let gone = [Upset::Gone];
    let at_the_start = [Upset::Nothing, Upset::BackTooLate];
    for upsets in [&twice[..], &gone, &at_the_start] {
        for direction in BOTH {
            let server = a_desk();
            let mut manager = DeviceManager::new(PulseBackend::at(Some(server.path())));
            let mut notices = Vec::new();
            manager.poll(&mut notices);
            manager.start().unwrap();
            server.upset(upsets);
            let choice = DeviceChoice::Specific(device(direction).id);
            let opened = match direction {
                Direction::Capture => matches!(manager.switch_capture(choice), Switch::Switched(_)),
                Direction::Playback => {
                    matches!(manager.switch_playback(choice), Switch::Switched(_))
                }
            };
            assert!(opened, "{upsets:?}");
            manager.poll(&mut notices);
            let broken = DeviceNotice::StreamBroken {
                direction,
                device: device(direction),
                status: StreamStatus::Lost,
            };
            assert!(notices.contains(&broken), "{upsets:?}: {notices:?}");
        }
    }
}

#[test]
fn a_server_that_refuses_a_device_that_is_there_is_asked_twice_and_believed() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    server.upset(&[Upset::Refused; 2]);
    let error = open(&mut backend, Direction::Playback).err();
    assert!(matches!(error, Some(DeviceError::Backend(_))), "{error:?}");
    assert_eq!(server.asked().len(), 2);

    // The same at the start: the device is there, so it is not lost.
    server.upset(&[Upset::Nothing, Upset::Refused]);
    let mut stream = open(&mut backend, Direction::Playback).unwrap();
    assert!(matches!(stream.start(), Err(DeviceError::Backend(_))));
    assert_eq!(stream.health().status(), StreamStatus::Ok);
}
