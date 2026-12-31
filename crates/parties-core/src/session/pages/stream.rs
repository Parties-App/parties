//! One stream of a page, from the wait before it is opened to its end.
//!
//! It reads and writes side by side: a server that takes nothing is still
//! heard, and one that says nothing still gets what the page says.

use core::time::Duration;
use std::future::pending;
use std::sync::{Arc, Mutex, PoisonError};

use parties_proto::frame::FrameCodec;
use parties_proto::limits::{PAGE_FRAMES_A_SECOND, PAGE_FRAMES_AT_ONCE};
use parties_proto::plugins::page::PageError;
use parties_proto::stream::StreamType;
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_proto::v2::page_server_frame::Kind as FromServer;
use parties_proto::v2::{OpenPage, PageClientFrame, PageServerFrame};
use parties_transport::{
    Connection, FrameReadError, FrameReader, FrameWriteError, FrameWriter, OpenStreamError,
    StreamError,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::limits::{PAGE_CLOSE_TIMEOUT, PAGE_OPEN_TIMEOUT};
use crate::page::{Desk, Pace, StreamEnd, ToWrite};
use crate::state::PartyClock;

/// What the pages of one connection share.
#[derive(Clone)]
pub(super) struct Line {
    pub connection: Connection,
    /// A place for each page the server has open for us, given back when both
    /// sides of its stream are over.
    pub places: Arc<Semaphore>,
    /// How often a page may be asked for.
    pub opens: Arc<Mutex<Pace>>,
}

/// A page that is asked for.
pub(super) struct Asked {
    pub line: Line,
    pub desk: Arc<Desk>,
    /// The number the desk gave the stream.
    pub stream: u64,
    pub open: OpenPage,
    /// Not before this has passed.
    pub wait: Duration,
    pub clock: PartyClock,
}

/// Both halves of an open stream.
struct Open {
    writer: FrameWriter<PageClientFrame>,
    reader: FrameReader<PageServerFrame>,
}

/// Why there is nothing more of a stream. `None`: the connection is gone, and
/// the session finds out itself what that means.
type Over = Option<StreamEnd>;

impl Asked {
    /// Opens the page and serves it until its stream ends. It says how, unless
    /// the page ended it, or the connection.
    pub async fn run(self) -> Over {
        let opening = async {
            let place = self.turn().await?;
            // It holds the place until the stream is over.
            let open = timeout(PAGE_OPEN_TIMEOUT, self.open()).await;
            Some((place, open.unwrap_or(Err(Some(StreamEnd::Silence)))))
        };
        let (_place, open) = tokio::select! {
            opened = opening => opened?,
            () = self.desk.closed() => return None,
        };
        let open = match open {
            Ok(open) => open,
            Err(over) => return over,
        };
        self.desk.opened(self.stream);
        self.serve(open).await
    }

    /// Waits until the page may be asked for.
    async fn turn(&self) -> Option<OwnedSemaphorePermit> {
        sleep(self.wait).await;
        let places = Arc::clone(&self.line.places);
        // They are never closed.
        let place = places.acquire_owned().await.ok()?;
        while let Err(at) = self.ask_now() {
            sleep_until(at).await;
        }
        Some(place)
    }

    fn ask_now(&self) -> Result<(), Instant> {
        let mut opens = self.line.opens.lock();
        let opens = opens.as_mut().map_err(PoisonError::get_mut);
        opens.unwrap_or_else(|opens| opens).take(Instant::now())
    }

    /// Asks for the page and waits for the answer.
    async fn open(&self) -> Result<Open, Over> {
        let opened = self.line.connection.open_stream(StreamType::Plugin).await;
        let (send, recv) = opened.map_err(|error| match error {
            OpenStreamError::Stream(error) => end_of(&error),
            OpenStreamError::NotAllowed(_) => Some(StreamEnd::Silence),
        })?;
        let mut open = Open {
            writer: FrameWriter::new(send, FrameCodec::PAGE_TO_SERVER),
            reader: FrameReader::new(recv, FrameCodec::PAGE_TO_CLIENT),
        };
        let asks = ToServer::Open(self.open.clone());
        // A server that does not take it says why.
        if let Err(over) = write(&mut open.writer, asks).await
            && over.is_none()
        {
            return Err(None);
        }
        let mut idle = idle_frames();
        loop {
            match read(&mut open.reader).await? {
                Some(FromServer::PartyTimeMs(time)) => {
                    self.clock.heard(time, self.line.connection.rtt());
                    return Ok(open);
                }
                Some(FromServer::End(end)) => return Err(Some(StreamEnd::Said(end))),
                Some(_) => return Err(Some(StreamEnd::BrokeRule)),
                None if idle.take(Instant::now()).is_ok() => {}
                None => return Err(Some(StreamEnd::BrokeRule)),
            }
        }
    }

    async fn serve(&self, open: Open) -> Over {
        let Open {
            mut writer,
            mut reader,
        } = open;
        let given_up = async {
            self.desk.closed().await;
            sleep(PAGE_CLOSE_TIMEOUT).await;
        };
        tokio::select! {
            // Why the server ended the page comes before what became of the
            // other half.
            biased;
            over = self.hear(&mut reader) => over,
            over = self.say(&mut writer) => over,
            () = given_up => None,
        }
    }

    /// Reads until the stream is over.
    async fn hear(&self, reader: &mut FrameReader<PageServerFrame>) -> Over {
        let mut idle = idle_frames();
        loop {
            let frame = match read(reader).await {
                Ok(frame) => frame,
                Err(over) => return over,
            };
            let understood = match frame {
                Some(FromServer::End(end)) => return Some(StreamEnd::Said(end)),
                Some(FromServer::Message(message)) => self.desk.message(self.stream, &message),
                Some(FromServer::Picture(part)) => self.desk.part(self.stream, &part),
                Some(FromServer::Taken(taken)) => self.desk.taken(self.stream, taken),
                // Nothing else says how much of these there may be.
                Some(FromServer::PartyTimeMs(time)) => {
                    self.clock.heard(time, self.line.connection.rtt());
                    count(&mut idle)
                }
                None => count(&mut idle),
            };
            if understood.is_err() {
                return Some(StreamEnd::BrokeRule);
            }
            // A server that pours never lets the reader wait.
            tokio::task::consume_budget().await;
        }
    }

    /// Writes what there is until the page is closed.
    async fn say(&self, writer: &mut FrameWriter<PageClientFrame>) -> Over {
        loop {
            let kind = match self.desk.to_write(self.stream) {
                ToWrite::Frame(kind) => kind,
                ToWrite::Nothing(until) => {
                    self.desk.writes(until).await;
                    continue;
                }
                ToWrite::End => {
                    // The server hands on what it has and ends its side.
                    let _ = writer.stream_mut().finish();
                    return pending().await;
                }
            };
            if let Err(over) = write(writer, kind).await {
                let over = over?;
                // The other half says more, if the server says anything.
                sleep(PAGE_CLOSE_TIMEOUT).await;
                return Some(over);
            }
        }
    }
}

/// How many frames that hold nothing a server may send.
fn idle_frames() -> Pace {
    Pace::new(PAGE_FRAMES_A_SECOND, PAGE_FRAMES_AT_ONCE)
}

fn count(idle: &mut Pace) -> Result<(), PageError> {
    let now = Instant::now();
    idle.take(now).map_err(|_| PageError::NoRoom)
}

/// The next frame; nothing for a kind a later version added.
async fn read(reader: &mut FrameReader<PageServerFrame>) -> Result<Option<FromServer>, Over> {
    match reader.next().await {
        Ok(Some(frame)) => Ok(frame.kind),
        Ok(None) => Err(Some(StreamEnd::Silence)),
        Err(error) => Err(end_of_reading(&error)),
    }
}

fn end_of_reading(error: &FrameReadError) -> Over {
    match error {
        FrameReadError::Stream(error) => end_of(error),
        // The transport closed the connection for it.
        FrameReadError::Frame(_) | FrameReadError::Truncated => None,
    }
}

async fn write(writer: &mut FrameWriter<PageClientFrame>, kind: ToServer) -> Result<(), Over> {
    let frame = PageClientFrame { kind: Some(kind) };
    match writer.send(&frame).await {
        Ok(()) => Ok(()),
        Err(FrameWriteError::Stream(error)) => Err(end_of(&error)),
        // Nothing the desk gives is longer than a frame may be.
        Err(FrameWriteError::Frame(_)) => Err(Some(StreamEnd::Silence)),
    }
}

fn end_of(error: &StreamError) -> Over {
    match error {
        StreamError::Reset(code) | StreamError::Stopped(code) => {
            Some(StreamEnd::Reset(Some(*code)))
        }
        StreamError::ResetUnknown(_) | StreamError::StoppedUnknown(_) => {
            Some(StreamEnd::Reset(None))
        }
        StreamError::Connection(_) => None,
        _ => Some(StreamEnd::Silence),
    }
}

#[cfg(test)]
mod tests {
    use parties_proto::codes::StreamResetCode;
    use parties_proto::frame::FrameError;

    use super::*;

    /// What cannot be read ends the connection, wherever in a frame it is
    /// noticed: the page is not asked for again on what is left of it.
    #[test]
    fn a_stream_that_cannot_be_read_is_an_end_of_the_connection() {
        let broken = [
            FrameReadError::Truncated,
            FrameReadError::Frame(FrameError::TooLong { len: 9, max: 8 }),
            FrameReadError::Stream(StreamError::Connection(
                parties_transport::ConnectionLost::TimedOut,
            )),
        ];
        for error in broken {
            assert_eq!(end_of_reading(&error), None, "{error}");
        }
        let code = StreamResetCode::Cancelled;
        let reset = FrameReadError::Stream(StreamError::Reset(code));
        let end = StreamEnd::Reset(Some(code));
        assert_eq!(end_of_reading(&reset), Some(end));
    }
}
