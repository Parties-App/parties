//! A request and its answer. Both go on in a task of ours, because wasmtime may
//! end what it drives as soon as the plugin has neither the answer nor an
//! interest in the request any more. What was handed over is still sent then,
//! for a while.

use std::error::Error as _;
use std::future::poll_fn;
use std::io;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use bytes::Bytes;
use http::{Request, Response};
use http_body::{Body as _, Frame};
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::client::conn::http1;
use tokio::sync::oneshot;
use tokio::task::yield_now;
use tokio::time::{Instant, Sleep, sleep};
use wasmtime_wasi_http::io::TokioIo;
use wasmtime_wasi_http::{Error, WasiBody};

use super::course::{Course, Observed, Silence, Upload};
use super::guest::Interest;
use super::wire::Stream;
use super::{Answered, heads};
use crate::limits::{SENT_BEHIND, WEB_BUFFER};
use crate::open::Connection;

/// What an exchange begins with.
pub(super) struct Order {
    pub(super) stream: Box<dyn Stream>,
    pub(super) course: Arc<Course>,
    pub(super) place: Arc<Connection>,
    pub(super) request: Request<WasiBody>,
    /// How long the other side may be silent before the answer.
    pub(super) first: Duration,
    /// And how long in it.
    pub(super) between: Duration,
    /// Closed when the plugin does not want to know what became of the request.
    pub(super) interest: Interest,
}

type Answer = Response<WasiBody>;
/// The connection as hyper drives it.
type Driven = Pin<Box<http1::Connection<TokioIo<Observed>, Upload>>>;

impl Order {
    pub(super) async fn send(self) -> Answered {
        let (answering, answered) = oneshot::channel();
        let (ending, ended) = oneshot::channel();
        tokio::spawn(self.run(answering, ending));
        let gone = Err(Error::HttpProtocolError);
        let answer = answered.await.unwrap_or(gone)?;
        let driving = async move {
            // wasmtime asks once before it gives the answer away, and gives
            // none when this failed already. It may have come with the answer.
            yield_now().await;
            ended.await.unwrap_or(Ok(()))
        };
        Ok((answer, Box::new(driving)))
    }

    async fn run(
        self,
        mut answering: oneshot::Sender<Result<Answer, Error>>,
        ending: oneshot::Sender<Result<(), Error>>,
    ) {
        let course = self.course;
        let observed = TokioIo::new(Observed::new(self.stream, &course));
        let mut builder = http1::Builder::new();
        builder.max_buf_size(WEB_BUFFER);
        let (mut sender, connection) = match builder.handshake(observed).await {
            Ok(parts) => parts,
            Err(error) => return drop(answering.send(Err(error.into()))),
        };
        let mut exchange = Exchange {
            course: Arc::clone(&course),
            connection: Some(Box::pin(connection)),
            interest: self.interest,
            time: None,
            is_late: false,
        };
        let method = self.request.method().clone();
        let request = self.request.map(|body| Upload::new(body, &method, &course));
        let answer = sender.send_request(request);
        let answer = exchange.answer(answer, &mut answering, self.first);
        let (back, returned) = oneshot::channel();
        let answer = answer.await.and_then(|answer| {
            let Some(mut answer) = answer else {
                return Ok(None);
            };
            heads::keep_alone(answer.headers_mut())?;
            if !heads::says_its_length(&answer) {
                course.ends_with_connection();
            }
            Ok(Some(answer.map(|incoming| {
                let body = Body {
                    incoming: Some(incoming),
                    patience: self.between,
                    silence: None,
                    course: Arc::clone(&course),
                    back: Some(back),
                    _place: self.place,
                };
                body.boxed_unsync()
            })))
        });
        drop(sender);
        let is_given_up = answer.is_err() && !course.is_sent();
        // The plugin may not wait for it any more: then the body comes back.
        if let Some(answer) = answer.transpose() {
            let _ = answering.send(answer);
        }
        let ended = if is_given_up {
            Ok(())
        } else {
            exchange.rest(returned).await
        };
        exchange.connection = None;
        let _ = ending.send(ended);
        exchange.end();
    }
}

struct Exchange {
    course: Arc<Course>,
    /// Until it is over.
    connection: Option<Driven>,
    interest: Interest,
    /// How long it still goes on when the plugin let go of all.
    time: Option<Pin<Box<Sleep>>>,
    is_late: bool,
}

impl Exchange {
    /// The answer, or nothing when nobody waits for it and all is sent.
    async fn answer(
        &mut self,
        answer: impl Future<Output = hyper::Result<Response<Incoming>>>,
        answering: &mut oneshot::Sender<Result<Answer, Error>>,
        first: Duration,
    ) -> Result<Option<Response<Incoming>>, Error> {
        let mut answer = pin!(answer);
        let mut silence = Silence::new(first);
        poll_fn(|context| {
            let ended = self.poll_connection(context);
            // The answer may have come before whatever ended the connection.
            match (answer.as_mut().poll(context), ended) {
                (Poll::Ready(Ok(answer)), _) => return Poll::Ready(Ok(Some(answer))),
                (_, Poll::Ready(Err(error))) | (Poll::Ready(Err(error)), _) => {
                    return Poll::Ready(Err(broken(error)));
                }
                (Poll::Pending, Poll::Ready(Ok(()))) => return Poll::Pending,
                (Poll::Pending, Poll::Pending) => self.course.ends_without_answer(),
            }
            if answering.poll_closed(context).is_ready() {
                if self.course.is_sent() {
                    return Poll::Ready(Ok(None));
                }
                if let Poll::Ready(late) = self.poll_time(context) {
                    return Poll::Ready(late.map(|()| None));
                }
            }
            ready!(silence.poll(context, &self.course));
            Poll::Ready(Err(Error::ConnectionReadTimeout))
        })
        .await
    }

    /// Goes on behind the first line of the answer. When the plugin gives the
    /// body back, what still comes is thrown away: whoever ends a connection
    /// over which something comes may take from the other side what that did
    /// not read yet.
    async fn rest(
        &mut self,
        mut returned: oneshot::Receiver<Option<Incoming>>,
    ) -> Result<(), Error> {
        let mut is_back = false;
        let mut unread = None;
        poll_fn(|context| {
            if !is_back && let Poll::Ready(body) = Pin::new(&mut returned).poll(context) {
                is_back = true;
                unread = body.ok().flatten();
            }
            while let Some(incoming) = &mut unread {
                let is_over = match Pin::new(incoming).poll_frame(context) {
                    // Who answers has heard the first line and the headers, so
                    // that nobody has to wait when that was all.
                    Poll::Pending if self.course.has_body() || !self.course.is_sent() => break,
                    Poll::Pending => true,
                    Poll::Ready(frame) => !matches!(frame, Some(Ok(_))),
                };
                if is_over {
                    // hyper ends the connection when nobody has the body.
                    unread = None;
                }
            }
            if let Poll::Ready(ended) = self.poll_connection(context) {
                return Poll::Ready(ended.map_err(broken));
            }
            if is_back {
                self.poll_time(context)
            } else {
                Poll::Pending
            }
        })
        .await
    }

    /// Ready when it is over.
    fn poll_connection(&mut self, context: &mut Context<'_>) -> Poll<hyper::Result<()>> {
        let Some(connection) = &mut self.connection else {
            return Poll::Ready(Ok(()));
        };
        let ended = ready!(connection.as_mut().poll(context));
        self.connection = None;
        Poll::Ready(ended)
    }

    /// Ready when the time is up that is left when the plugin has no hold on the
    /// answer. It begins when all is sent or nobody wants to know about that.
    fn poll_time(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Error>> {
        if self.time.is_none() && !self.course.is_sent() {
            let _ = ready!(Pin::new(&mut self.interest).poll(context));
        }
        let time = self.time.get_or_insert_with(behind);
        ready!(time.as_mut().poll(context));
        self.is_late = true;
        Poll::Ready(Err(Error::ConnectionWriteTimeout))
    }

    /// Ends the connection: in good order when the request went out whole, and
    /// else so that the other side sees that it did not.
    fn end(self) {
        let Some(line) = self.course.take_left() else {
            return;
        };
        if self.is_late || !self.course.is_sent() {
            drop(line);
        } else if self.course.has_body() {
            let end = self.time.map(|time| time.deadline());
            let left = end.map(|end| end.saturating_duration_since(Instant::now()));
            line.close_in(left.unwrap_or(SENT_BEHIND));
        } else {
            // Who answers has heard the first line and the headers.
            line.close();
        }
    }
}

/// The time that is left for what nobody waits for.
fn behind() -> Pin<Box<Sleep>> {
    Box::pin(sleep(SENT_BEHIND))
}

/// Why a connection ended.
fn broken(error: hyper::Error) -> Error {
    let source = error.source();
    let source = source.and_then(|source| source.downcast_ref::<io::Error>());
    match source {
        Some(source) if source.kind() == io::ErrorKind::TimedOut => Error::ConnectionWriteTimeout,
        _ => error.into(),
    }
}

/// The body of an answer, whose sender may not be silent for too long.
struct Body {
    /// Until its end.
    incoming: Option<Incoming>,
    patience: Duration,
    /// Since the plugin waits for more. How long it takes to come back for
    /// that is not the sender's fault.
    silence: Option<Silence>,
    course: Arc<Course>,
    /// Whoever drives the connection gets what is left.
    back: Option<oneshot::Sender<Option<Incoming>>>,
    /// What came of the answer may be here still when the connection is over.
    _place: Arc<Connection>,
}

impl Drop for Body {
    fn drop(&mut self) {
        if let Some(back) = self.back.take() {
            let _ = back.send(self.incoming.take());
        }
    }
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Error>>> {
        let this = &mut *self;
        let Some(incoming) = &mut this.incoming else {
            return Poll::Ready(None);
        };
        if let Poll::Ready(frame) = Pin::new(incoming).poll_frame(context) {
            this.silence = None;
            if frame.is_none() {
                this.incoming = None;
            }
            return Poll::Ready(frame.map(|frame| frame.map_err(Error::from)));
        }
        let patience = this.patience;
        let silence = this.silence.get_or_insert_with(|| Silence::new(patience));
        ready!(silence.poll(context, &this.course));
        Poll::Ready(Some(Err(Error::ConnectionReadTimeout)))
    }

    fn is_end_stream(&self) -> bool {
        let incoming = self.incoming.as_ref();
        incoming.is_none_or(http_body::Body::is_end_stream)
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.incoming.as_ref().map_or(
            http_body::SizeHint::with_exact(0),
            http_body::Body::size_hint,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use futures_util::stream;
    use http::Method;
    use http_body_util::{Empty, StreamBody};
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
    use tokio::net::TcpStream;

    use super::super::wire::Wire;
    use super::*;
    use crate::network::shortage::tests::refuse;
    use crate::network::tests::{listener, reach};

    fn order(stream: DuplexStream, request: Request<WasiBody>, interest: Interest) -> Order {
        Order {
            stream: Box::new(stream),
            course: Course::new(),
            place: reach(&[], None).place().expect("a place"),
            request,
            first: Duration::from_secs(5),
            between: Duration::from_secs(5),
            interest,
        }
    }

    /// The clock goes on by itself while everybody waits.
    #[tokio::test(start_paused = true)]
    async fn an_upload_goes_on_for_as_long_as_somebody_asks_about_it() {
        for is_asked in [true, false] {
            let (stream, mut peer) = tokio::io::duplex(1000);
            // It takes three times as long as what nobody asks about has.
            let pieces = stream::unfold(0, async |count| {
                sleep(SENT_BEHIND / 10).await;
                let piece = Ok(Frame::data(Bytes::from_static(b"x")));
                (count < 30).then_some((piece, count + 1))
            });
            let mut request = Request::new(StreamBody::new(pieces).boxed_unsync());
            *request.method_mut() = Method::POST;
            let (interested, interest) = oneshot::channel();
            let _interested = is_asked.then_some(interested);
            let hears = async {
                let first = &mut [0; 3];
                peer.read_exact(first).await.expect("a request");
                let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
                peer.write_all(answer).await.expect("it is heard");
                let mut rest = Vec::new();
                peer.read_to_end(&mut rest).await.expect("a good end");
                rest.ends_with(b"0\r\n\r\n")
            };
            let asks = async {
                let answer = order(stream, request, interest).send().await;
                let (answer, driving) = answer.expect("an answer");
                drop(answer);
                Box::into_pin(driving).await.is_ok()
            };
            assert_eq!(tokio::join!(asks, hears), (is_asked, is_asked));
        }
    }

    #[tokio::test]
    async fn a_system_that_stays_short_is_like_a_peer_that_takes_nothing() {
        for (refusals, is_answered) in [(4, true), (usize::MAX, false)] {
            let (listener, address) = listener();
            let stream = TcpStream::connect(address).await.expect("it listens");
            let peer = std::thread::spawn(move || {
                let (mut peer, _) = listener.accept().expect("it came");
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    peer.read_exact(&mut byte).ok()?;
                    head.extend(byte);
                }
                peer.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
                    .ok()?;
                String::from_utf8(head).ok()
            });
            let body = Empty::new().map_err(|never| match never {});
            let (_interested, interest) = oneshot::channel();
            let (nobody, _) = tokio::io::duplex(1);
            let mut order = order(nobody, Request::new(body.boxed_unsync()), interest);
            let patience = Duration::from_millis(500);
            let traffic = Arc::clone(&reach(&[], None).traffic);
            order.stream = Box::new(Wire::new(
                stream,
                &traffic,
                &order.place,
                &order.course,
                patience,
            ));
            refuse(refusals);
            let start = Instant::now();
            let answer = order.send().await.map(drop);
            refuse(0);
            if is_answered {
                answer.expect("an answer");
            } else {
                assert!(matches!(answer, Err(Error::ConnectionWriteTimeout)));
                assert!(start.elapsed() >= patience);
            }
            let heard = peer.join().expect("it does not panic");
            assert_eq!(
                heard.as_deref(),
                is_answered.then_some("GET / HTTP/1.1\r\n\r\n")
            );
        }
    }

    #[tokio::test]
    async fn the_headers_of_an_answer_do_not_keep_what_they_were_read_into() {
        let (stream, mut peer) = tokio::io::duplex(1000);
        let body = Empty::new().map_err(|never| match never {});
        let (_interested, interest) = oneshot::channel();
        let order = order(stream, Request::new(body.boxed_unsync()), interest);
        let head = b"HTTP/1.1 200 OK\r\none: 1\r\ntwo: 2\r\ncontent-length: 0\r\n\r\n";
        let answers = async {
            let first = &mut [0; 3];
            peer.read_exact(first).await.expect("a request");
            peer.write_all(head).await.expect("it is heard");
        };
        let (answer, ()) = tokio::join!(order.send(), answers);
        let (answer, _driving) = answer.expect("an answer");
        let place = |name| answer.headers()[name].as_bytes().as_ptr().addr();
        // That is how far from each other they were.
        assert_ne!(place("two").wrapping_sub(place("one")), "1\r\ntwo: ".len());
    }
}
