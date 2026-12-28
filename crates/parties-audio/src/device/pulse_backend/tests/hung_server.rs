//! Servers that hang, each in its own way. None may hold the thread that asks.

use core::time::Duration;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Instant;

use pulseaudio::ClientError;
use socket2::{Domain, SockAddr, Socket, Type};

use super::super::server::{ANSWER_TIMEOUT, Connection, wait};
use super::fake_server::Upset;
use super::{STEP, a_desk};
use crate::device::pulse_backend::PulseBackend;
use crate::device::{AudioBackend, DeviceChoice, DeviceError};

/// What the machine may take on top of the time that was given.
const SLACK: Duration = Duration::from_secs(2);

/// Runs `ask` on a thread of its own, so that one that waits without an end
/// fails the test and does not hold it, and says how long it took.
fn timed<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> (T, Duration) {
    let (done, answer) = channel();
    thread::spawn(move || {
        let start = Instant::now();
        let _ = done.send((ask(), start.elapsed()));
    });
    answer.recv_timeout(STEP).expect("it waits without an end")
}

fn open_speakers(path: PathBuf) -> Option<DeviceError> {
    let mut backend = PulseBackend::at(Some(path));
    backend.open_playback(&DeviceChoice::Default).err()
}

#[test]
fn an_answer_that_does_not_come_is_not_waited_for_without_an_end() {
    let never = core::future::pending::<Result<(), ClientError>>();
    let soon = Instant::now() + Duration::from_millis(20);
    assert_eq!(wait(never, soon), Err(DeviceError::NoServer));
}

#[test]
fn a_server_that_takes_the_connection_and_says_nothing_is_no_server() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("native");
    let _listener = UnixListener::bind(&path).unwrap();
    let (error, took) = timed(move || open_speakers(path));
    assert_eq!(error, Some(DeviceError::NoServer));
    assert!(took < ANSWER_TIMEOUT + SLACK, "{took:?}");
}

/// Both tries and the second look at the devices have one time together.
#[test]
fn a_server_that_is_slow_with_every_answer_is_not_asked_beyond_the_time() {
    let server = a_desk();
    server.upset(&[Upset::BackTooLate]);
    // Twelve answers would be needed, seven of them for the first try.
    server.be_slow(Duration::from_millis(300));
    let path = server.path();
    let (error, took) = timed(move || open_speakers(path));
    assert_eq!(error, Some(DeviceError::NoServer));
    assert!(took < ANSWER_TIMEOUT + SLACK, "{took:?}");
    assert_eq!(server.asked().len(), 1, "the first try was made");
}

#[test]
fn a_server_whose_queue_is_full_is_not_waited_for() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("native");
    // It never accepts, and has room for one that waits.
    let listener = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
    listener.bind(&SockAddr::unix(&path).unwrap()).unwrap();
    listener.listen(0).unwrap();
    let _first = UnixStream::connect(&path).unwrap();
    // The client looks every second, for as long as it is so.
    for _ in 0..3 {
        let path = path.clone();
        let (error, took) = timed(move || open_speakers(path));
        assert_eq!(error, Some(DeviceError::NoServer));
        assert!(took < ANSWER_TIMEOUT / 2, "{took:?}");
    }
}

#[test]
fn a_greeting_that_comes_a_byte_at_a_time_has_an_end() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("native");
    let listener = UnixListener::bind(&path).unwrap();
    // It never gets to the end of the twenty bytes every message begins with.
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        // A socket that is closed with something unread ends otherwise.
        let mut greeting = [0; 1_024];
        let _ = socket.read(&mut greeting);
        while socket.write_all(&[0]).is_ok() {
            thread::sleep(Duration::from_millis(600));
        }
    });
    let patience = Duration::from_millis(300);
    let (error, took) = timed(move || {
        let deadline = Instant::now() + patience;
        Connection::open_with(&path, vec![vec![0; 256]], deadline).err()
    });
    assert_eq!(error, Some(DeviceError::NoServer));
    assert!(took >= patience, "it was answered: {took:?}");
    assert!(took < patience + SLACK, "{took:?}");
    // The socket was closed, so nothing on our side reads on.
    server.join().unwrap();
}
