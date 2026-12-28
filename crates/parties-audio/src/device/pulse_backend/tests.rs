//! No test here reaches the sound server of the machine: what they talk to is
//! a stand-in on a socket of their own (`fake_server`).

mod fake_server;
mod hung_server;
mod placement;

use core::time::Duration;
use std::ffi::CString;
use std::time::Instant;

use pulseaudio::protocol::{SinkInfo, SourceInfo};

use self::fake_server::{FakeServer, sink, source};
use super::devices::Listing;
use super::server::{Connection, cookies, read_cookies, socket};
use super::*;
use crate::device::{DeviceId, DeviceInfo};

/// How long a step of the threads may take.
const STEP: Duration = Duration::from_secs(10);

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < STEP, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn bytes(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.iter().flat_map(|sample| sample.to_le_bytes());
    bytes.collect()
}

fn a_desk() -> FakeServer {
    let server = FakeServer::start();
    server.set_sinks(vec![sink(1, "desk", "Desk Speakers")], "desk");
    server.set_sources(vec![source(2, "mic", "Desk Microphone")], "mic");
    server
}

/// The value of a variable in an environment that has `set` alone.
fn value(set: &[(&str, &str)], name: &str) -> Option<String> {
    let entry = set.iter().find(|(variable, _)| *variable == name);
    entry.map(|(_, value)| (*value).to_owned())
}

#[test]
fn the_cookie_is_looked_for_where_the_server_keeps_it() {
    let at = |set: &[(&str, &str)]| {
        let found = cookies(|name| value(set, name)).into_iter();
        let text = found.map(|path| path.to_string_lossy().into_owned());
        text.collect::<Vec<_>>()
    };
    let home = ("HOME", "/home/a");
    let usual = ["/home/a/.config/pulse/cookie", "/home/a/.pulse-cookie"];
    assert_eq!(at(&[home]), usual);
    let config = ("XDG_CONFIG_HOME", "/c");
    let named = ("PULSE_COOKIE", "/k");
    let all = ["/k", "/c/pulse/cookie", usual[0], usual[1]];
    assert_eq!(at(&[home, config, named]), all);
    assert_eq!(at(&[]), [""; 0]);
}

#[test]
fn a_cookie_always_has_its_length() {
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: &[u8]| {
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let missing = folder.path().join("missing");
    let cut = write("cut", &[7; 12]);
    let whole = write("whole", &[7; 256]);
    let blank = vec![0; 256];
    let found = read_cookies(vec![missing, cut, whole]);
    assert_eq!(found, [vec![7; 256], blank.clone()]);
    assert_eq!(read_cookies(Vec::new()), [blank]);
}

#[test]
fn the_server_is_where_the_environment_says() {
    let at = |set: &[(&str, &str)]| {
        let found = socket(|name| value(set, name));
        found.map(|path| path.to_string_lossy().into_owned())
    };
    let runtime = ("XDG_RUNTIME_DIR", "/run/user/1");
    assert_eq!(at(&[runtime]).as_deref(), Some("/run/user/1/pulse/native"));
    let own = ("PULSE_RUNTIME_PATH", "/run/p");
    assert_eq!(at(&[runtime, own]).as_deref(), Some("/run/p/native"));
    for (server, path) in [
        ("unix:/tmp/a", Some("/tmp/a")),
        ("/tmp/a", Some("/tmp/a")),
        ("{5f3e}unix:/tmp/a", Some("/tmp/a")),
        ("tcp:elsewhere:4713 unix:/tmp/a", Some("/tmp/a")),
        // Another machine is not this one: no way round to the usual place.
        ("tcp:elsewhere:4713", None),
        ("", Some("/run/user/1/pulse/native")),
    ] {
        assert_eq!(at(&[runtime, ("PULSE_SERVER", server)]).as_deref(), path);
    }
    assert_eq!(at(&[]), None);
}

#[test]
fn what_the_speakers_play_is_no_microphone() {
    let mut monitor: SourceInfo = source(1, "desk.monitor", "Monitor of Desk Speakers");
    monitor.monitor_of_sink_index = Some(0);
    let name = |name: &str| CString::new(name).unwrap();

    // What a server says of a computer without a microphone.
    let monitors = Listing::microphones(&[monitor.clone()], Some(&name("desk.monitor")));
    assert_eq!(DeviceList::from(monitors), DeviceList::default());

    let sources = [monitor, source(2, "mic", "Desk Microphone")];
    let list = DeviceList::from(Listing::microphones(&sources, Some(&name("mic"))));
    assert_eq!(list.devices, [DeviceInfo::new("mic", "Desk Microphone")]);
    assert_eq!(list.default, Some(DeviceId::new("mic")));
}

#[test]
fn speakers_nobody_hears_are_no_speakers() {
    let null: SinkInfo = sink(1, "auto_null", "Dummy Output");
    let mut nameless = sink(2, "desk", "");
    nameless.description = None;
    let default = CString::new("auto_null").unwrap();
    let list = DeviceList::from(Listing::speakers(&[null.clone(), nameless], Some(&default)));
    assert_eq!(list.devices, [DeviceInfo::new("desk", "desk")]);
    // The default of the server is none to us: what there is takes its place.
    assert_eq!(list.default, Some(DeviceId::new("desk")));

    let nothing = DeviceList::from(Listing::speakers(&[null], Some(&default)));
    assert_eq!(nothing, DeviceList::default());
}

#[test]
fn without_a_server_there_are_no_devices_until_one_comes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("native");
    for socket in [None, Some(path.clone())] {
        let mut backend = PulseBackend::at(socket);
        for direction in [Direction::Capture, Direction::Playback] {
            assert_eq!(backend.devices(direction), Ok(DeviceList::default()));
        }
        let default = DeviceChoice::Default;
        assert_eq!(
            backend.open_playback(&default).err(),
            Some(DeviceError::NoServer)
        );
        assert_eq!(
            backend.open_capture(&default).err(),
            Some(DeviceError::NoServer)
        );
    }
    assert!(DeviceError::NoServer.may_pass());

    let backend = PulseBackend::at(Some(path.clone()));
    assert_eq!(
        backend.devices(Direction::Playback),
        Ok(DeviceList::default())
    );
    let server = FakeServer::at(folder, path);
    server.set_sinks(vec![sink(1, "desk", "Desk Speakers")], "desk");
    let list = backend.devices(Direction::Playback).unwrap();
    assert_eq!(list.default, Some(DeviceId::new("desk")));
}

#[test]
fn a_server_that_lets_us_not_in_says_so() {
    let server = a_desk();
    server.want_cookie([7; 256]);
    let greet = |bytes: &[u8]| {
        let cookies = bytes.iter().map(|byte| vec![*byte; 256]).collect();
        Connection::open_with(&server.path(), cookies, deadline()).err()
    };
    // The privacy settings of the system have no part in it.
    let refused = greet(&[1, 0]);
    assert!(
        matches!(&refused, Some(DeviceError::Backend(why)) if why.contains("AccessDenied")),
        "{refused:?}"
    );
    // The first cookie that was found may be of another server.
    assert_eq!(greet(&[1, 7, 0]), None);
}

#[test]
fn speakers_play_what_the_ring_has_once_they_are_started() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let mut opened = backend.open_playback(&DeviceChoice::Default).unwrap();
    assert_eq!(opened.sample_rate, 48_000);
    // The server says 480. What is told leaves room for one that takes more.
    assert_eq!(opened.period_frames, Some(640));
    let device = DeviceInfo::new("desk", "Desk Speakers");
    assert_eq!(*opened.stream.device(), device);

    // The server asked for its buffer already. Nothing is taken before the
    // start, or the sound would begin with what the ring did not have yet.
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(opened.stream.health().callbacks(), 0);

    // It has room for four periods and gets the three that are there. The
    // fourth may wait, and no silence is put in its place.
    let first: Vec<f32> = (0..2 * 1_440_u16).map(f32::from).collect();
    assert!(opened.samples.write_all(&first));
    opened.stream.start().unwrap();
    until("the server gets the sound", || !server.played().is_empty());
    assert_eq!(server.played(), bytes(&first));

    // With its next request it gets what has come since, right behind.
    assert!(opened.samples.write_all(&[0.125, 0.25]));
    server.ask(1);
    let before = bytes(&first).len();
    until("the rest comes", || server.played().len() > before);
    assert_eq!(server.played()[before..], bytes(&[0.125, 0.25]));
    assert_eq!(opened.samples.stats().underflow(), 0);

    // More than a period may not wait: the server is about to run dry, and
    // what is beyond is silence.
    server.ask(2);
    until("silence comes", || server.played().len() > before + 8);
    assert_eq!(server.played()[before + 8..], bytes(&[0.0; 4]));
    assert_eq!(opened.samples.stats().underflow(), 4);
    assert_eq!(opened.stream.health().status(), StreamStatus::Ok);
}

#[test]
fn a_microphone_fills_the_ring_once_it_is_started() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let choice = DeviceChoice::Specific(DeviceId::new("mic"));
    let mut opened = backend.open_capture(&choice).unwrap();
    server.say(&[0.5, -0.25]);
    assert_eq!(opened.samples.available(), 0);
    opened.stream.start().unwrap();
    until("the ring gets the sound", || {
        opened.samples.available() == 2
    });
    let mut heard = [0.0; 2];
    opened.samples.read(&mut heard);
    assert_eq!(heard, [0.5, -0.25]);
}

#[test]
fn a_stream_may_not_be_moved_from_the_device_it_was_opened_on() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let _speakers = backend.open_playback(&DeviceChoice::Default).unwrap();
    let _microphone = backend.open_capture(&DeviceChoice::Default).unwrap();
    let may_not_move: Vec<bool> = server.asked().iter().map(|flags| flags.no_move).collect();
    assert_eq!(may_not_move, [true, true]);
}

#[test]
fn a_device_that_is_not_there_does_not_open() {
    let server = FakeServer::start();
    let mut backend = PulseBackend::at(Some(server.path()));
    assert_eq!(
        backend.open_capture(&DeviceChoice::Default).err(),
        Some(DeviceError::NoDevice(Direction::Capture))
    );
    let gone = DeviceId::new("headset");
    assert_eq!(
        backend
            .open_playback(&DeviceChoice::Specific(gone.clone()))
            .err(),
        Some(DeviceError::NotFound(gone))
    );
}

#[test]
fn a_stream_is_lost_with_its_device_and_not_with_another() {
    let server = a_desk();
    let headset = || sink(7, "headset", "Headset");
    let desk = |index| sink(index, "desk", "Desk Speakers");
    server.set_sinks(vec![desk(1), headset()], "desk");
    let mut backend = PulseBackend::at(Some(server.path()));
    let open = |backend: &mut PulseBackend| backend.open_playback(&DeviceChoice::Default).unwrap();
    let look = |backend: &PulseBackend| backend.devices(Direction::Playback).unwrap();

    let first = open(&mut backend);
    server.set_sinks(vec![desk(1)], "desk");
    look(&backend);
    assert_eq!(first.stream.health().status(), StreamStatus::Ok);

    // It came back before anybody looked, and the stream is not on it.
    server.set_sinks(vec![desk(9)], "desk");
    look(&backend);
    assert_eq!(first.stream.health().status(), StreamStatus::Lost);

    let second = open(&mut backend);
    server.set_sinks(vec![headset()], "headset");
    look(&backend);
    assert_eq!(second.stream.health().status(), StreamStatus::Lost);
}

#[test]
fn a_server_that_ends_takes_the_streams_with_it_and_the_next_one_serves() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let speakers = backend.open_playback(&DeviceChoice::Default).unwrap();
    let microphone = backend.open_capture(&DeviceChoice::Default).unwrap();
    server.hang_up();
    // Without a list in between.
    for health in [speakers.stream.health(), microphone.stream.health()] {
        until("the stream is lost", || {
            health.status() == StreamStatus::Lost
        });
    }
    // The connection of the lists went as well. The next look has a new one.
    assert_eq!(
        backend.devices(Direction::Playback),
        Ok(DeviceList::default())
    );
    assert!(backend.open_playback(&DeviceChoice::Default).is_ok());
}

#[test]
fn streams_that_were_dropped_are_forgotten_without_a_list() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let kept = backend.open_capture(&DeviceChoice::Default).unwrap();
    for _ in 0..5 {
        drop(backend.open_playback(&DeviceChoice::Default).unwrap());
        // The callbacks hold the health until the connection has ended.
        until("the stream is gone", || server.connections() == 2);
        until("its health is gone", || {
            let placed = backend.placed.borrow();
            placed.last().unwrap().health.strong_count() == 0
        });
    }
    // The one that is open, and the last that was dropped.
    assert_eq!(backend.placed.borrow().len(), 2);
    assert_eq!(kept.stream.health().status(), StreamStatus::Ok);
}

#[test]
fn a_stream_that_is_dropped_leaves_the_server() {
    let server = a_desk();
    let mut backend = PulseBackend::at(Some(server.path()));
    let opened = backend.open_playback(&DeviceChoice::Default).unwrap();
    assert_eq!(server.connections(), 2);
    drop(opened);
    until("one connection is left", || server.connections() == 1);
    drop(backend);
    until("none is left", || server.connections() == 0);
}
