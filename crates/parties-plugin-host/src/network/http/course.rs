//! How far an exchange is. Who sends the request, who waits for the answer and
//! who ends the connection each see a part of it; here they tell each other.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker, ready};
use std::time::Duration;

use bytes::Bytes;
use http::Method;
use http_body::{Body, Frame, SizeHint};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Instant, Sleep, sleep};
use wasmtime_wasi_http::{Error, WasiBody};

use super::wire::{Line, Stream};
use crate::limits::SENT_BEHIND;
use crate::meter::lock;
use crate::network::traffic::Direction;

/// What the plugin handed over of the body of its request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HandedOver {
    Partly,
    Whole,
    /// It ended the body with an error. Whoever gets it has to see that.
    BrokenOff,
}

struct State {
    handed_over: HandedOver,
    has_body: bool,
    /// All of the request is with the system.
    is_sent: bool,
    /// Until when the other side was not silent.
    since: Instant,
    /// Whether receiving and sending wait for our own line.
    held_back: [bool; 2],
    /// Who waits to be told that nothing more comes.
    listener: Option<Waker>,
    /// It is told that though the plugin still has something to say.
    matters_at_once: bool,
    /// The connection, when nobody drives it any more.
    left: Option<Line>,
}

impl Drop for State {
    /// Nobody was left who would have ended the connection: the run is over.
    fn drop(&mut self) {
        if self.is_sent
            && let Some(line) = self.left.take()
        {
            line.close_in(SENT_BEHIND);
        }
    }
}

pub(super) struct Course(Mutex<State>);

impl Course {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(State {
            handed_over: HandedOver::Partly,
            has_body: false,
            is_sent: false,
            since: Instant::now(),
            held_back: [false; 2],
            listener: None,
            matters_at_once: false,
            left: None,
        })))
    }

    /// The other side took or said something.
    pub(super) fn moves(&self) {
        lock(&self.0).since = Instant::now();
    }

    /// Whether one direction waits for our own line.
    pub(super) fn holds_back(&self, direction: Direction, holds: bool) {
        let mut state = lock(&self.0);
        let held = &mut state.held_back[usize::from(direction == Direction::Out)];
        if std::mem::replace(held, holds) && !holds {
            state.since = Instant::now();
        }
    }

    /// Until when the other side had no reason to say something.
    fn quiet_since(&self) -> Instant {
        let state = lock(&self.0);
        if state.held_back.contains(&true) {
            Instant::now()
        } else {
            state.since
        }
    }

    fn hands_over(&self, how: HandedOver) {
        let mut state = lock(&self.0);
        if state.handed_over == HandedOver::Partly {
            state.handed_over = how;
        }
    }

    /// Whether there was more than a first line and headers.
    pub(super) fn has_body(&self) -> bool {
        lock(&self.0).has_body
    }

    pub(super) fn is_sent(&self) -> bool {
        lock(&self.0).is_sent
    }

    /// Nothing waits here any more.
    fn is_flushed(&self) {
        let mut state = lock(&self.0);
        if state.handed_over == HandedOver::Whole && !state.is_sent {
            state.is_sent = true;
            state.since = Instant::now();
            if let Some(listener) = state.listener.take() {
                listener.wake();
            }
        }
    }

    /// Ready when it matters that nothing more comes. Before all is sent it is
    /// held back, but not from an answer that waits for its end while the
    /// plugin may wait for the answer.
    fn poll_end(&self, context: &Context<'_>) -> Poll<()> {
        let mut state = lock(&self.0);
        let matters = match state.handed_over {
            HandedOver::Partly => state.matters_at_once,
            HandedOver::Whole => state.is_sent,
            HandedOver::BrokenOff => true,
        };
        if matters {
            return Poll::Ready(());
        }
        state.listener = Some(context.waker().clone());
        Poll::Pending
    }

    /// The answer ends where the connection does.
    pub(super) fn ends_with_connection(&self) {
        let mut state = lock(&self.0);
        state.matters_at_once = true;
        if let Some(listener) = state.listener.take() {
            listener.wake();
        }
    }

    /// There is no answer. When its end was held back there never will be one.
    pub(super) fn ends_without_answer(&self) {
        let is_held_back = lock(&self.0).listener.is_some();
        if is_held_back {
            self.ends_with_connection();
        }
    }

    pub(super) fn leave(&self, line: Line) {
        lock(&self.0).left = Some(line);
    }

    pub(super) fn take_left(&self) -> Option<Line> {
        lock(&self.0).left.take()
    }
}

/// How long the other side may be silent. What it does not hear because of us
/// or has yet to take is not held against it.
pub(super) struct Silence {
    patience: Duration,
    since: Instant,
    timer: Pin<Box<Sleep>>,
}

impl Silence {
    pub(super) fn new(patience: Duration) -> Self {
        Self {
            patience,
            since: Instant::now(),
            timer: Box::pin(sleep(patience)),
        }
    }

    /// Ready when it was silent for too long.
    pub(super) fn poll(&mut self, context: &mut Context<'_>, course: &Course) -> Poll<()> {
        loop {
            ready!(self.timer.as_mut().poll(context));
            let end = self.since.max(course.quiet_since()) + self.patience;
            if end <= Instant::now() {
                return Poll::Ready(());
            }
            self.timer.as_mut().reset(end);
        }
    }
}

/// Whether the other side waits for a body when it hears this method.
fn expects_body(method: &Method) -> bool {
    !matches!(
        *method,
        Method::GET
            | Method::HEAD
            | Method::OPTIONS
            | Method::TRACE
            | Method::CONNECT
            | Method::DELETE
    )
}

/// The body of a request on its way to whoever sends it.
pub(super) struct Upload {
    body: WasiBody,
    course: Arc<Course>,
    /// The other side waits for a body, and nothing was asked for yet.
    owes_length: bool,
}

impl Upload {
    pub(super) fn new(body: WasiBody, method: &Method, course: &Arc<Course>) -> Self {
        Self {
            owes_length: expects_body(method),
            body,
            course: Arc::clone(course),
        }
    }
}

impl Drop for Upload {
    /// It is let go of when there is nothing more to send. When the connection
    /// failed it does not matter.
    fn drop(&mut self) {
        self.course.hands_over(HandedOver::Whole);
    }
}

impl Body for Upload {
    type Data = Bytes;
    type Error = Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        self.owes_length = false;
        let frame = ready!(Pin::new(&mut self.body).poll_frame(context));
        match &frame {
            Some(Ok(_)) => lock(&self.course.0).has_body = true,
            Some(Err(_)) => self.course.hands_over(HandedOver::BrokenOff),
            None => {}
        }
        Poll::Ready(frame)
    }

    fn is_end_stream(&self) -> bool {
        // hyper says nothing of a length when there is no body, and servers
        // refuse that where they wait for one. So it hears of an empty one.
        !self.owes_length && self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        if self.body.is_end_stream() {
            return SizeHint::with_exact(0);
        }
        self.body.size_hint()
    }
}

/// A connection as the one who speaks HTTP over it sees it.
pub(super) struct Observed {
    stream: Box<dyn Stream>,
    course: Arc<Course>,
}

impl Observed {
    pub(super) fn new(stream: Box<dyn Stream>, course: &Arc<Course>) -> Self {
        Self {
            stream,
            course: Arc::clone(course),
        }
    }
}

impl AsyncRead for Observed {
    /// hyper stops to send as soon as it hears that nothing more comes, though
    /// the other side may still listen.
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = bytes.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(context, bytes))?;
        if bytes.filled().len() == before {
            ready!(self.course.poll_end(context));
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Observed {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    /// It is asked when nothing waits before the stream.
    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(Pin::new(&mut self.stream).poll_flush(context))?;
        self.course.is_flushed();
        Poll::Ready(Ok(()))
    }

    /// A good end is only said behind a whole request.
    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.course.is_sent() {
            Pin::new(&mut self.stream).poll_shutdown(context)
        } else {
            Poll::Ready(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use futures_util::stream;
    use http_body_util::{BodyExt, StreamBody};

    use super::*;
    use crate::network::http::wire::tests::filled;

    fn hears_end(course: &Course) -> bool {
        let context = Context::from_waker(Waker::noop());
        course.poll_end(&context).is_ready()
    }

    #[test]
    fn an_end_waits_for_what_is_still_to_be_sent() {
        let course = Course::new();
        assert!(!hears_end(&course));
        course.hands_over(HandedOver::Whole);
        assert!(!hears_end(&course));
        course.is_flushed();
        assert!(hears_end(&course));

        // Nobody will send the rest of this one.
        let course = Course::new();
        course.hands_over(HandedOver::BrokenOff);
        assert!(hears_end(&course));
        course.is_flushed();
        assert!(!course.is_sent());
    }

    #[test]
    fn a_body_that_ended_badly_is_never_sent() {
        let context = &mut Context::from_waker(Waker::noop());
        for is_good in [true, false] {
            let end = if is_good {
                Ok(Frame::data(Bytes::new()))
            } else {
                Err(Error::InternalError(None))
            };
            let course = Course::new();
            let body = StreamBody::new(stream::iter([end])).boxed_unsync();
            let mut upload = Upload::new(body, &Method::POST, &course);
            let frame = Pin::new(&mut upload).poll_frame(context);
            assert!(matches!(frame, Poll::Ready(Some(frame)) if frame.is_ok() == is_good));
            drop(upload);
            course.is_flushed();
            assert_eq!(course.is_sent(), is_good);
        }
    }

    #[test]
    fn an_answer_that_ends_with_the_connection_ends_at_once() {
        let course = Course::new();
        course.ends_with_connection();
        assert!(hears_end(&course));

        // Nothing came that would be held back, and then something does.
        let course = Course::new();
        course.ends_without_answer();
        assert!(!hears_end(&course));
        course.ends_without_answer();
        assert!(hears_end(&course));
    }

    #[tokio::test]
    async fn what_was_sent_when_the_run_ends_still_arrives() {
        for is_whole in [true, false] {
            let (_reach, line, mut peer, sent) = filled().await;
            let course = Course::new();
            if is_whole {
                course.hands_over(HandedOver::Whole);
            }
            course.is_flushed();
            course.leave(line);
            drop(course);
            let heard = std::thread::spawn(move || peer.read_to_end(&mut Vec::new()));
            let heard = heard.join().expect("it does not panic").ok();
            assert_eq!(heard, is_whole.then_some(sent));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn who_has_no_reason_to_speak_is_not_silent() {
        let course = Course::new();
        let second = Duration::from_secs(1);
        let start = Instant::now();
        let mut silence = Silence::new(second);
        let working = async {
            // It takes something, and then cannot because of our line.
            sleep(second * 3 / 4).await;
            course.moves();
            sleep(second * 3 / 4).await;
            course.holds_back(Direction::Out, true);
            sleep(second * 5).await;
            course.holds_back(Direction::Out, false);
            std::future::pending::<()>().await;
        };
        tokio::select! {
            () = std::future::poll_fn(|context| silence.poll(context, &course)) => {}
            () = working => {}
        }
        let expected = second * 15 / 2;
        let took = start.elapsed();
        assert!(
            took >= expected && took < expected + second / 10,
            "{took:?}"
        );
    }
}
