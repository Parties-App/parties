//! What is done when the system has no memory left for the network.
//!
//! It says so to whoever writes, though the connection is as good as before,
//! and the socket counts as writable all the while. So the same bytes are
//! written again after a pause. On macOS all programs share that memory: 64
//! to 512 MiB, by how much the machine has (`ncl_table` of its kernel).

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use tokio::time::{Sleep, sleep};

use crate::limits::SHORTAGE_PAUSE;

/// "No buffer space available". The standard library has no name for it.
#[cfg(windows)]
const NO_BUFFERS: i32 = 10_055;
#[cfg(target_vendor = "apple")]
const NO_BUFFERS: i32 = 55;
#[cfg(not(any(windows, target_vendor = "apple")))]
const NO_BUFFERS: i32 = 105;

/// The most bytes of a connection that are written at a time.
///
/// macOS may take a part of a longer piece, run out of memory for the rest and
/// tell only of that, so that nobody knows what to write again. It takes a
/// piece of this length whole or not at all: that much has to be free before it
/// begins (`sb_lowat` in `sosend` of its kernel).
#[cfg(target_vendor = "apple")]
pub(super) const WHOLE_WRITE: usize = 2048;
#[cfg(not(target_vendor = "apple"))]
pub(super) const WHOLE_WRITE: usize = crate::limits::NETWORK_STEP;

/// Whether the system took nothing because it is short of memory. Then the same
/// may be written again.
pub(super) fn is_short(error: &io::Error) -> bool {
    error.raw_os_error() == Some(NO_BUFFERS) || error.kind() == io::ErrorKind::OutOfMemory
}

/// Every write to the network goes through here, so that a test can be a system
/// that is short.
pub(super) fn attempt<T>(write: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    if tests::is_refused() {
        return Err(io::Error::from_raw_os_error(NO_BUFFERS));
    }
    write()
}

/// Where one stream waits until it is worth to try again.
#[derive(Default)]
pub(super) struct Shortage {
    pause: Option<Pin<Box<Sleep>>>,
    /// The last write was refused for it.
    is_there: bool,
}

impl Shortage {
    pub(super) fn begin(&mut self) {
        self.pause = Some(Box::pin(sleep(SHORTAGE_PAUSE)));
        self.is_there = true;
    }

    pub(super) fn end(&mut self) {
        self.is_there = false;
    }

    pub(super) fn is_there(&self) -> bool {
        self.is_there
    }

    /// Ready when the pause is over, or there is none.
    pub(super) fn poll_over(&mut self, context: &mut Context<'_>) -> Poll<()> {
        if let Some(pause) = &mut self.pause {
            ready!(pause.as_mut().poll(context));
            self.pause = None;
        }
        Poll::Ready(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::future::poll_fn;
    use std::io::{ErrorKind, Read};
    use std::net::UdpSocket;
    use std::time::{Duration, Instant};

    use bytes::Bytes;
    use wasmtime_wasi::p2::OutputStream;

    use super::*;
    use crate::limits::SENT_BEHIND;
    use crate::network::Family;
    use crate::network::streams::Output;
    use crate::network::tests::{full, reach};
    use crate::network::udp::Udp;

    thread_local! {
        static REFUSALS: Cell<usize> = const { Cell::new(0) };
    }

    /// The system refuses so many writes of this thread, those that come next.
    pub(in crate::network) fn refuse(count: usize) {
        REFUSALS.set(count);
    }

    pub(super) fn is_refused() -> bool {
        let left = REFUSALS.get();
        REFUSALS.set(left.saturating_sub(1));
        left > 0
    }

    /// Bytes that show it when some are missing or come twice.
    pub(in crate::network) fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|index| (index % 251) as u8).collect()
    }

    #[test]
    fn nothing_else_is_a_shortage() {
        let too_long = if cfg!(windows) {
            10_040
        } else if cfg!(target_vendor = "apple") {
            40
        } else {
            90
        };
        let raw = io::Error::from_raw_os_error;
        for (error, expected) in [
            (raw(NO_BUFFERS), true),
            (ErrorKind::OutOfMemory.into(), true),
            (raw(too_long), false),
            (ErrorKind::ConnectionReset.into(), false),
            (ErrorKind::PermissionDenied.into(), false),
        ] {
            assert_eq!(is_short(&error), expected, "{error:?}");
        }
    }

    #[tokio::test]
    async fn what_a_stream_sends_in_a_shortage_arrives_once() {
        let (_reach, mut socket, mut peer) = full().await;
        let mut sending = socket.send().expect("it is connected");
        let said = pattern(30_000);
        let start = Instant::now();
        let mut left = &said[..];
        while !left.is_empty() {
            // Before every piece, and with pauses in between.
            refuse(2);
            let written = poll_fn(|context| sending.poll_write(context, left)).await;
            left = &left[written.expect("it only has to wait")..];
            assert_eq!(REFUSALS.get(), 0);
        }
        assert!(start.elapsed() >= 2 * SHORTAGE_PAUSE);
        drop((sending, socket));
        let heard = std::thread::spawn(move || {
            let mut heard = Vec::new();
            peer.read_to_end(&mut heard).map(|_| heard)
        });
        let heard = heard.join().expect("it does not panic");
        assert_eq!(heard.expect("a good end"), said);
    }

    #[tokio::test]
    async fn what_is_sent_behind_a_stream_waits_for_a_while() {
        for (refusals, arrives) in [(3, true), (usize::MAX, false)] {
            let (reach, mut socket, mut peer) = full().await;
            let (mut output, end) = Output::new(socket.send().expect("it is connected"));
            drop(socket);
            tokio::time::pause();
            refuse(refusals);
            let said = pattern(1000);
            output.write(Bytes::from(said.clone())).expect("it fits");
            drop((output, end));
            tokio::time::sleep(SENT_BEHIND / 2).await;
            assert_eq!(REFUSALS.get() == 0, arrives);
            if !arrives {
                assert!(reach.place().is_err(), "its place is taken");
            }
            tokio::time::sleep(SENT_BEHIND).await;
            refuse(0);
            tokio::time::resume();
            let mut heard = Vec::new();
            let is_good = peer.read_to_end(&mut heard).is_ok();
            assert_eq!((is_good, heard == said), (arrives, arrives));
            while reach.place().is_err() {
                sleep(Duration::from_millis(5)).await;
            }
        }
    }

    #[tokio::test]
    async fn a_datagram_waits_for_the_system_as_well() {
        let peer = UdpSocket::bind("127.0.0.1:0").expect("a port");
        let hears_for = |time| peer.set_read_timeout(Some(time)).expect("it is open");
        let address = peer.local_addr().expect("its address");
        let socket = Udp::new(&reach(&[address], None), Family::V4).expect("a socket");
        let start = Instant::now();
        refuse(3);
        let sent = socket.send(b"newer", Some(address)).await;
        assert!(sent.is_ok(), "{sent:?}");
        assert!(start.elapsed() >= 3 * SHORTAGE_PAUSE);

        // Whoever does not wait is told when to come again.
        let start = Instant::now();
        refuse(1);
        let sent = socket.try_send(b"older", Some(address));
        assert!(matches!(sent, Ok(false)), "{sent:?}");
        socket.ready_to_send().await;
        assert!(start.elapsed() >= SHORTAGE_PAUSE);
        let sent = socket.try_send(b"older", Some(address));
        assert!(matches!(sent, Ok(true)), "{sent:?}");

        let mut heard = [0; 8];
        hears_for(Duration::from_secs(5));
        for said in ["newer", "older"] {
            let len = peer.recv(&mut heard).expect("it came");
            assert_eq!(&heard[..len], said.as_bytes());
        }
        hears_for(Duration::from_millis(100));
        let nothing = peer.recv(&mut heard).expect_err("it came once");
        let is_over = matches!(nothing.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut);
        assert!(is_over, "{nothing:?}");
    }

    #[tokio::test]
    async fn a_datagram_that_is_refused_costs_nothing() {
        let peer = "127.0.0.1:9".parse().expect("an address");
        let socket = Udp::new(&reach(&[peer], None), Family::V4).expect("a socket");
        socket.bind(Family::V4.unspecified()).expect("a port");
        // Twelve times what the line saves up. Without room on it nothing is
        // tried.
        refuse(50);
        for left in (0..50).rev() {
            let sent = socket.try_send(&[0; 60_000], Some(peer));
            assert!(matches!(sent, Ok(false)), "{sent:?}");
            assert_eq!(REFUSALS.get(), left);
        }
    }
}
