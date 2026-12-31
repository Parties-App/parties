//! A client that has a page of a plugin open and shows nothing: it speaks the
//! stream `0x05` and keeps to its rules, unless a test has it break one.

use parties_proto::codes::StreamResetCode;
use parties_proto::plugins::page::{ArrivedPicture, PictureParts, Took, Untaken, cost};
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_proto::v2::page_server_frame::Kind as FromServer;
use parties_proto::v2::{
    OpenPage, PageClientFrame, PageEnd, PageEndReason, PageServerFrame, page_client_frame,
};
use parties_transport::{FrameReadError, FrameWriteError, FrameWriter, StreamError};

use super::*;

/// What a page hears.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Time(u64),
    Text(String),
    /// The plugin took something.
    Taken,
    /// A part of a picture that is not whole yet.
    Part,
    Picture(ArrivedPicture),
    End(PageEndReason),
    /// The server ended its side without a word.
    Silence,
}

/// An open page, or one that wants to be.
pub struct Page {
    pub send: FrameWriter<PageClientFrame>,
    recv: FrameReader<PageServerFrame>,
    untaken: Untaken,
    /// It sends without asking for room, so that what it reckons is wrong.
    blurts: bool,
    took: Took,
    /// It says what it took. One that does not gets no more after a while.
    pub says_taken: bool,
    parts: PictureParts,
    /// What it was told of its end beside the reason.
    pub end: Option<PageEnd>,
}

/// Awaits what takes several steps. The time that comes every half a minute
/// makes it no longer.
pub async fn in_time<T>(steps: impl Future<Output = T>) -> T {
    let done = tokio::time::timeout(LONG, steps).await;
    done.expect("the page hears what it waits for in time")
}

impl Page {
    /// Asks for a page and waits for nothing.
    pub async fn ask(by: &Raw, activity_id: u64) -> Self {
        let mut page = Self::stream(by).await;
        let open = OpenPage {
            activity_id,
            language: "en".to_owned(),
        };
        page.write(ToServer::Open(open)).await.expect("written");
        page
    }

    /// A stream for a page on which nothing was said yet.
    pub async fn stream(by: &Raw) -> Self {
        let opened = soon(by.session.connection.open_stream(StreamType::Plugin)).await;
        let (send, recv) = opened.expect("a stream");
        Self {
            send: FrameWriter::new(send, FrameCodec::PAGE_TO_SERVER),
            recv: FrameReader::new(recv, FrameCodec::PAGE_TO_CLIENT),
            untaken: Untaken::default(),
            blurts: false,
            took: Took::default(),
            says_taken: true,
            parts: PictureParts::default(),
            end: None,
        }
    }

    /// One that is open: the first it hears is the time.
    pub async fn open(by: &Raw, activity_id: u64) -> Self {
        let mut page = Self::ask(by, activity_id).await;
        match page.next().await {
            Heard::Time(_) => page,
            other => panic!("it opens, and not {other:?}"),
        }
    }

    /// Why there is none.
    pub async fn refused(by: &Raw, activity_id: u64) -> PageEndReason {
        match Self::ask(by, activity_id).await.next().await {
            Heard::End(reason) => reason,
            other => panic!("it is refused, and not {other:?}"),
        }
    }

    pub async fn write(&mut self, kind: page_client_frame::Kind) -> Result<(), FrameWriteError> {
        let frame = PageClientFrame { kind: Some(kind) };
        soon(self.send.send(&frame)).await
    }

    /// Says something to the plugin, once there is room for it. What comes in
    /// the meantime is left out, but for the texts.
    pub async fn tell(&mut self, text: &str) -> Vec<String> {
        in_time(async {
            let mut heard = Vec::new();
            while !self.untaken.has_room(text.len()) {
                if let Heard::Text(text) = self.next().await {
                    heard.push(text);
                }
            }
            self.untaken.send(text.len()).expect("there is room");
            let message = ToServer::Message(Bytes::copy_from_slice(text.as_bytes()));
            self.write(message).await.expect("written");
            heard
        })
        .await
    }

    /// Says something without asking whether there is room.
    pub async fn blurt(&mut self, len: usize) -> Result<(), FrameWriteError> {
        self.blurts = true;
        self.write(ToServer::Message(Bytes::from(vec![b'x'; len])))
            .await
    }

    /// The next it hears.
    pub async fn next(&mut self) -> Heard {
        let next = tokio::time::timeout(LONG, self.recv.next()).await;
        let frame = match next.expect("it hears something in time") {
            Ok(Some(frame)) => frame,
            Ok(None) => return Heard::Silence,
            Err(error) => panic!("the stream of the page fails: {error}"),
        };
        self.understand(frame.kind.expect("a frame this client knows"))
            .await
    }

    /// With what the server reset the stream.
    pub async fn reset(&mut self) -> StreamResetCode {
        in_time(async {
            loop {
                let next = tokio::time::timeout(LONG, self.recv.next()).await;
                match next.expect("it is reset in time") {
                    Ok(Some(_)) => {}
                    Err(FrameReadError::Stream(StreamError::Reset(code))) => return code,
                    other => panic!("it is reset, and not {other:?}"),
                }
            }
        })
        .await
    }

    async fn understand(&mut self, kind: FromServer) -> Heard {
        match kind {
            FromServer::PartyTimeMs(now) => Heard::Time(now),
            FromServer::Message(data) => {
                let taken = self.took.message(data.len());
                self.tell_taken(taken.expect("no longer than a plugin may say"))
                    .await;
                Heard::Text(String::from_utf8(data.into()).expect("the plugin writes text"))
            }
            FromServer::Taken(credit) => {
                let taken = self.untaken.take(credit);
                assert!(taken.is_ok() || self.blurts, "it was not sent: {credit:?}");
                Heard::Taken
            }
            FromServer::Picture(part) => {
                let taken = self.took.take(cost(part.data.len()));
                self.tell_taken(taken).await;
                let picture = self.parts.add(&part).expect("a part of a picture");
                picture.map_or(Heard::Part, Heard::Picture)
            }
            FromServer::End(end) => {
                self.end = Some(end);
                Heard::End(end.reason())
            }
        }
    }

    async fn tell_taken(&mut self, taken: Option<u32>) {
        if let Some(taken) = taken.filter(|_| self.says_taken) {
            // The page may be over by now, and then nobody wants to know.
            let _ = self.write(ToServer::Taken(taken)).await;
        }
    }

    /// The next text, whatever comes before it.
    pub async fn text(&mut self) -> String {
        in_time(async {
            loop {
                match self.next().await {
                    Heard::Text(text) => return text,
                    end @ (Heard::End(_) | Heard::Silence) => panic!("a text, and not {end:?}"),
                    _ => {}
                }
            }
        })
        .await
    }

    /// The next picture that is whole, or gone.
    pub async fn picture(&mut self) -> ArrivedPicture {
        in_time(async {
            loop {
                match self.next().await {
                    Heard::Picture(picture) => return picture,
                    Heard::End(reason) => panic!("a picture, and not the end: {reason:?}"),
                    _ => {}
                }
            }
        })
        .await
    }

    /// Asks the plugin, and hears its answer.
    pub async fn obeys(&mut self, order: &str) -> String {
        let before = self.tell(order).await;
        assert!(before.is_empty(), "nothing else was said: {before:?}");
        self.text().await
    }

    /// The end, and the texts before it. Nothing comes behind it.
    pub async fn over(&mut self) -> (PageEndReason, Vec<String>) {
        in_time(async {
            let mut heard = Vec::new();
            loop {
                match self.next().await {
                    Heard::Text(text) => heard.push(text),
                    Heard::End(reason) => {
                        assert_eq!(self.next().await, Heard::Silence);
                        return (reason, heard);
                    }
                    Heard::Silence => panic!("it says why"),
                    _ => {}
                }
            }
        })
        .await
    }

    /// Closes it, and waits until the server has as well.
    pub async fn close(mut self) {
        in_time(async {
            self.send.stream_mut().finish().expect("it is open");
            loop {
                match self.next().await {
                    Heard::Silence => return,
                    Heard::End(reason) => panic!("it was closed, and not over: {reason:?}"),
                    _ => {}
                }
            }
        })
        .await
    }
}
