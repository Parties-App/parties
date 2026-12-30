//! How a connection ends when the other side may still have to take something.
//! It has a while for that. Then the connection is cut: else the system would
//! keep what is left for as long as the other side is there, and nobody would
//! count it.

#[cfg(windows)]
use std::io;
use std::sync::Arc;
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

use socket2::SockRef;
use tokio::net::TcpStream;

#[cfg(windows)]
use super::shortage::{attempt, is_short};
#[cfg(not(windows))]
use super::tcp::{Receiving, Sending};
use crate::open::Connection;

/// How soon it is looked whether something was taken. The longer it takes the
/// less often, up to [`LONGEST_PAUSE`].
#[cfg(windows)]
const PAUSE: Duration = Duration::from_millis(10);
#[cfg(windows)]
const LONGEST_PAUSE: Duration = Duration::from_millis(250);

/// Tells the other side that no more bytes come.
///
/// Once that was said nothing makes Windows let go of what is left. So it is
/// said when all was taken, by a thread, for this may be the end of the run.
/// When nobody else has a hold on the connection the other side has so long.
#[cfg(windows)]
pub(super) fn say_end(stream: &Arc<TcpStream>, place: &Arc<Connection>, time: Duration) {
    // With room for one byte there is none before all was taken. The connection
    // may be gone already.
    let _ = SockRef::from(&**stream).set_send_buffer_size(1);
    if is_taken(stream) {
        return finish(stream);
    }
    let (stream, place) = (Arc::clone(stream), Arc::clone(place));
    // Without a thread it is not said, and the system goes on alone.
    let _ = std::thread::Builder::new()
        .name("plugin-closing".into())
        .spawn(move || {
            let mut alone = None;
            let mut pause = PAUSE;
            while !is_taken(&stream) {
                if Arc::strong_count(&stream) == 1
                    && alone.get_or_insert_with(Instant::now).elapsed() >= time
                {
                    let _ = stream.set_zero_linger();
                    return drop((stream, place));
                }
                std::thread::sleep(pause);
                pause = (pause * 5 / 4).min(LONGEST_PAUSE);
            }
            finish(&stream);
        });
}

/// Whether the other side has all that was sent, or is gone.
#[cfg(windows)]
fn is_taken(stream: &TcpStream) -> bool {
    let sent = attempt(|| SockRef::from(stream).send(&[]));
    let waits = |error: io::Error| error.kind() == io::ErrorKind::WouldBlock || is_short(&error);
    sent.map_or_else(|error| !waits(error), |_| true)
}

/// Tells the other side that no more bytes come. The system may keep what is
/// left for a while.
#[cfg(not(windows))]
pub(super) fn say_end(stream: &Arc<TcpStream>, _place: &Arc<Connection>, _time: Duration) {
    finish(stream);
}

pub(super) fn finish(stream: &TcpStream) {
    // The other side may be gone already.
    let _ = SockRef::from(stream).shutdown(std::net::Shutdown::Write);
}

/// Waits until the other side says an end as well: then it has everything.
/// Without a runtime the run is over, and the system goes on alone.
#[cfg(not(windows))]
pub(super) fn hear_end(mut receiving: Receiving, mut sending: Sending, time: Duration) {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        sending.finish();
        runtime.spawn(async move {
            let is_over = tokio::time::timeout(time, receiving.hear_out()).await;
            if is_over.is_err() {
                sending.give_up();
            }
        });
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::network::shortage::tests::refuse;
    use crate::network::tests::{fill, full, listener};

    #[tokio::test]
    async fn a_shortage_does_not_look_as_if_all_was_taken() {
        let (_listener, address) = listener();
        let stream = TcpStream::connect(address).await.expect("it listens");
        refuse(1);
        assert!(!is_taken(&stream));
        assert!(is_taken(&stream));
    }

    #[tokio::test]
    async fn whoever_still_hears_the_other_side_is_not_cut_off() {
        let (reach, mut socket, mut peer) = full().await;
        let _receiving = socket.receive().expect("it is connected");
        let mut sending = socket.send().expect("it is connected");
        let sent = fill(&mut sending).await;
        drop(socket);
        let patience = Some(Duration::from_secs(5));
        peer.set_read_timeout(patience).expect("it is open");
        sending.close_in(Duration::from_millis(100));
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(reach.place().is_err(), "its place is taken");
        let heard = std::thread::spawn(move || peer.read_to_end(&mut Vec::new()));
        let heard = heard.join().expect("it does not panic");
        assert_eq!(heard.expect("a good end"), sent);
    }
}
