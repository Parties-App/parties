//! What a connection of HTTP goes over.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Sleep, sleep};

use super::course::Course;
#[cfg(not(windows))]
use crate::network::closing;
use crate::network::tcp::{Receiving, Sending};
use crate::network::traffic::{Direction, Traffic};
use crate::open::Connection;

/// Encrypted or not.
pub(super) trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// The two directions of a connection. It is cut when it is dropped, for then
/// the other side did not get everything, and nothing of it is to stay behind,
/// not even with the system.
pub(super) struct Line(Option<(Receiving, Sending)>);

impl Line {
    /// Ends it in good order. The other side has everything.
    pub(super) fn close(mut self) {
        self.0 = None;
    }

    /// The same when the other side may still have to take something. It has so
    /// long for that.
    pub(super) fn close_in(mut self, time: Duration) {
        let Some((receiving, sending)) = self.0.take() else {
            return;
        };
        #[cfg(not(windows))]
        closing::hear_end(receiving, sending, time);
        #[cfg(windows)]
        {
            drop(receiving);
            sending.close_in(time);
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if let Some((_, sending)) = &mut self.0 {
            sending.give_up();
        }
    }
}

/// The connection itself, whose bytes are counted as those of any socket. When
/// nobody speaks over it any more it goes back to the [`Course`].
pub(super) struct Wire {
    line: Line,
    course: Arc<Course>,
    /// How long the peer may take nothing.
    patience: Duration,
    /// Since the peer takes nothing.
    stuck: Option<Pin<Box<Sleep>>>,
}

impl Wire {
    pub(super) fn new(
        stream: TcpStream,
        traffic: &Arc<Traffic>,
        place: &Arc<Connection>,
        course: &Arc<Course>,
        patience: Duration,
    ) -> Self {
        let stream = Arc::new(stream);
        let receiving = Receiving::new(&stream, traffic, place);
        let sending = Sending::new(&stream, traffic, place);
        Self {
            line: Line(Some((receiving, sending))),
            course: Arc::clone(course),
            patience,
            stuck: None,
        }
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.course.leave(Line(self.line.0.take()));
    }
}

impl AsyncRead for Wire {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let Some((receiving, _)) = &mut this.line.0 else {
            return Poll::Ready(Ok(()));
        };
        let read = receiving.poll_read(context, bytes.initialize_unfilled());
        this.course
            .holds_back(Direction::In, receiving.is_held_back());
        bytes.advance(ready!(read)?);
        this.course.moves();
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Wire {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let Some((_, sending)) = &mut this.line.0 else {
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        };
        let written = sending.poll_write(context, bytes);
        // That it waits for the line is not the fault of the peer.
        let is_held_back = sending.is_held_back();
        this.course.holds_back(Direction::Out, is_held_back);
        if written.is_ready() {
            this.course.moves();
        }
        let is_short = sending.is_short();
        if written.is_ready() || (is_held_back && !is_short) {
            this.stuck = None;
            return written;
        }
        if is_held_back {
            // The line is busy in the middle of a shortage, which goes on.
            return Poll::Pending;
        }
        let patience = this.patience;
        let stuck = this.stuck.get_or_insert_with(|| Box::pin(sleep(patience)));
        ready!(stuck.as_mut().poll(context));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }

    fn poll_flush(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// How the connection ends is decided when nobody speaks over it any more.
    fn poll_shutdown(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::io::{ErrorKind, Read};
    use std::time::Instant;

    use tokio::io::AsyncWriteExt;

    use super::*;
    use crate::network::Reach;
    use crate::network::shortage::tests::refuse;
    use crate::network::tests::{fill, full, listener, reach};
    use crate::network::traffic::AllTraffic;

    #[tokio::test]
    async fn who_is_held_back_by_the_line_is_not_given_up() {
        let (listener, address) = listener();
        let stream = TcpStream::connect(address).await.expect("it listens");
        let (mut peer, _) = listener.accept().expect("it came");
        let heard = std::thread::spawn(move || peer.read_to_end(&mut Vec::new()));
        // The line of all plugins has a megabit: 30,000 bytes take a quarter
        // of a second.
        let all = Arc::new(AllTraffic::new(1000, 1, Instant::now()));
        let traffic = Arc::new(Traffic::new(all, Instant::now()));
        let place = reach(&[], None).place().expect("a place");
        let course = Course::new();
        let patience = Duration::from_millis(100);
        let mut wire = Wire::new(stream, &traffic, &place, &course, patience);
        for _ in 0..4 {
            let written = wire.write_all(&[0; 30_000]).await;
            written.expect("it only has to wait");
        }
        drop(wire);
        course.take_left().expect("the connection").close();
        let heard = heard.join().expect("it does not panic");
        assert_eq!(heard.expect("a good end"), 120_000);
    }

    #[tokio::test]
    async fn a_busy_line_does_not_hide_a_shortage() {
        let (_listener, address) = listener();
        let stream = TcpStream::connect(address).await.expect("it listens");
        let all = Arc::new(AllTraffic::new(1000, 1, Instant::now()));
        let traffic = Arc::new(Traffic::new(all, Instant::now()));
        let place = reach(&[], None).place().expect("a place");
        let patience = Duration::from_millis(500);
        let mut wire = Wire::new(stream, &traffic, &place, &Course::new(), patience);
        refuse(usize::MAX);
        let start = Instant::now();
        // Others take what there is on the line again and again, so that about
        // every other try has to wait for it.
        let others = async {
            loop {
                for step in [1000, 10] {
                    while traffic.take(Direction::Out, step, Instant::now()).is_ok() {}
                }
                sleep(Duration::from_millis(10)).await;
            }
        };
        let written = tokio::select! {
            written = wire.write_all(&[0; 600]) => written,
            () = others => unreachable!("they go on"),
        };
        refuse(0);
        let error = written.expect_err("nobody takes it");
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        let took = start.elapsed();
        assert!(took >= patience && took < 4 * patience, "{took:?}");
    }

    #[tokio::test]
    async fn a_shortage_that_is_over_does_not_count_the_time_on_the_line() {
        let (listener, address) = listener();
        let stream = TcpStream::connect(address).await.expect("it listens");
        let (mut peer, _) = listener.accept().expect("it came");
        let all = Arc::new(AllTraffic::new(1000, 1000, Instant::now()));
        let traffic = Arc::new(Traffic::new(all, Instant::now()));
        let place = reach(&[], None).place().expect("a place");
        let patience = Duration::from_millis(400);
        let mut wire = Wire::new(stream, &traffic, &place, &Course::new(), patience);
        refuse(1);
        wire.write_all(b"x").await.expect("it is over soon");
        // Now the other side takes nothing for a moment.
        let quiet = Duration::from_millis(100);
        while let Ok(written) = tokio::time::timeout(quiet, wire.write(&[0; 10_000])).await {
            written.expect("it is open");
        }
        // Then it takes all, but the line is busy for longer than the patience,
        // and the system short of memory once more when that is over.
        let busy = Instant::now() + 2 * patience;
        while traffic.take(Direction::Out, 1000, busy).is_ok() {}
        let heard = std::thread::spawn(move || peer.read_to_end(&mut Vec::new()));
        refuse(1);
        wire.write_all(&[0; 10_000])
            .await
            .expect("it takes what it gets");
        assert!(Instant::now() > busy, "the line was busy");
        drop(wire);
        // How it ends is not what is asked here.
        let _ = heard.join().expect("it does not panic");
    }

    /// A connection that has the last place, with more in it than the other side
    /// took, and how much that is.
    pub(in crate::network::http) async fn filled() -> (Arc<Reach>, Line, std::net::TcpStream, usize)
    {
        let (reach, mut socket, peer) = full().await;
        let receiving = socket.receive().expect("it is connected");
        let mut sending = socket.send().expect("it is connected");
        let sent = fill(&mut sending).await;
        (reach, Line(Some((receiving, sending))), peer, sent)
    }

    async fn has_place(reach: &Reach) {
        while reach.place().is_err() {
            sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn what_was_said_arrives_when_somebody_takes_it() {
        let (reach, line, mut peer, sent) = filled().await;
        line.close_in(Duration::from_secs(20));
        sleep(Duration::from_millis(300)).await;
        assert!(reach.place().is_err(), "its place is taken");
        let heard = std::thread::spawn(move || peer.read_to_end(&mut Vec::new()));
        let free = tokio::time::timeout(Duration::from_secs(10), has_place(&reach)).await;
        free.expect("its place is free");
        let heard = heard.join().expect("it does not panic");
        assert_eq!(heard.expect("a good end"), sent);
    }

    #[tokio::test]
    async fn whoever_takes_nothing_is_cut_off() {
        let (reach, line, mut peer, _) = filled().await;
        let start = Instant::now();
        line.close_in(Duration::from_secs(1));
        let free = tokio::time::timeout(Duration::from_secs(5), has_place(&reach)).await;
        free.expect("its place is free");
        assert!(start.elapsed() > Duration::from_millis(900));
        let end = peer.read_to_end(&mut Vec::new()).expect_err("a bad end");
        assert_eq!(end.kind(), ErrorKind::ConnectionReset);
    }
}
