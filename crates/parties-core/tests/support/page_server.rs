//! A server with one activity of a plugin, whose pages a test answers frame by
//! frame, right or wrong.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use core::time::Duration;

use parties_core::{Page, PageEvent, PageOver, SessionHandle};
use parties_proto::bytes::Bytes;
use parties_proto::codes::{CloseCode, StreamResetCode};
use parties_proto::frame::FrameCodec;
use parties_proto::stream::StreamType;
use parties_proto::v2::page_client_frame::Kind as FromPage;
use parties_proto::v2::page_server_frame::Kind as ToPage;
use parties_proto::v2::{
    self, Activity, OpenPage, PageClientFrame, PageEnd, PageEndReason, PageServerFrame, Plugin,
    PluginPart, Ready, event,
};
use parties_transport::{
    Connection, FrameReader, FrameWriter, RecvStream, SendStream, ServerConfig,
};

use super::support::{Client, GENERAL, Peer, STEP, TestServer, snapshot, soon};

pub const MUSIC: &str = "org.example.music";
pub const ACTIVITY: u64 = 900;
/// The first of January 2026.
pub const START: u64 = 1_767_225_600_000;

/// Long enough for a page that asks again without a reason to do so.
const A_WHILE: Duration = Duration::from_secs(2);

pub fn plugin() -> Plugin {
    let face = PluginPart {
        size: 1,
        sha512: vec![7; 64].into(),
    };
    Plugin {
        id: MUSIC.to_owned(),
        version: "1.0.0".to_owned(),
        face: Some(face),
        ..Plugin::default()
    }
}

/// The plugin runs, and so does its activity.
pub fn playing() -> Ready {
    Ready {
        plugins: vec![plugin()],
        activities: vec![Activity {
            id: ACTIVITY,
            plugin_id: MUSIC.to_owned(),
            channel_id: GENERAL,
            started_by: 8,
            status: None,
        }],
        party_time_ms: START,
        ..snapshot("Night Shift")
    }
}

/// The plugin was started again, as it was before.
pub fn runs_again() -> event::Body {
    event::Body::PluginChanged(v2::PluginChanged {
        plugin: Some(plugin()),
    })
}

pub struct Stage {
    pub server: TestServer,
    pub client: Client,
    pub peer: Peer,
    pub member: SessionHandle,
}

impl Stage {
    pub async fn new(seed: u8) -> Self {
        Self::with_client(seed, Client::new(seed)).await
    }

    pub async fn with_client(seed: u8, client: Client) -> Self {
        let mut server = TestServer::start_with(seed, playing(), ServerConfig::default());
        let session = client.join(&server).await;
        let peer = server.peer().await;
        let member = client.engine.session(session).expect("the session");
        Self {
            server,
            client,
            peer,
            member,
        }
    }

    /// Opens a page. The server has not answered yet.
    pub async fn asks(&self) -> (Page, Side) {
        let page = self.member.open_page(ACTIVITY, "pt-BR").await;
        (page.expect("a page"), Side::next(&self.peer).await)
    }

    /// Opens a page that is open on both sides.
    pub async fn opens(&self) -> (Page, Side) {
        let (mut page, mut side) = self.asks().await;
        side.time(START).await;
        assert_eq!(soon(page.next()).await, Some(PageEvent::Began));
        (page, side)
    }

    /// The server drops the connection, and the session comes back.
    pub async fn reconnects(&mut self) {
        self.peer.close(CloseCode::ServerShutdown);
        self.peer = self.server.peer().await;
    }

    /// Whether the session still answers: a request goes to the server and
    /// back.
    pub async fn is_well(&mut self) {
        let member = self.member.clone();
        let asked = tokio::spawn(async move { member.request(v2::DeleteChannel::default()).await });
        let request = self.peer.request().await;
        self.peer.ok(request.request_id, None).await;
        // What the answer holds is not the point.
        drop(soon(asked).await.expect("the request ends"));
    }
}

/// The next page the client asks for. It asks for the face of the plugin as
/// well, which this server does not send.
async fn page_stream(connection: &Connection) -> (SendStream, RecvStream) {
    loop {
        let incoming = connection.accept_stream().await;
        let incoming = incoming.expect("the connection is good");
        let (kind, mut send, recv) = soon(incoming.accept()).await.expect("a stream with a type");
        if kind == StreamType::Plugin {
            return (send, recv);
        }
        assert_eq!(kind, StreamType::Download);
        send.reset(StreamResetCode::Cancelled);
    }
}

/// The server's side of a page.
pub struct Side {
    pub open: OpenPage,
    pub writer: FrameWriter<PageServerFrame>,
    pub reader: FrameReader<PageClientFrame>,
}

impl Side {
    /// The next page the client asks for.
    pub async fn next(peer: &Peer) -> Self {
        Self::within(STEP, peer).await
    }

    /// The same, when it may take this long.
    pub async fn within(time: Duration, peer: &Peer) -> Self {
        let page = tokio::time::timeout(time, page_stream(&peer.connection)).await;
        let (send, recv) = page.expect("a page is asked for in time");
        Self::of(send, recv).await
    }

    /// The page that is asked for on this stream.
    pub async fn of(send: SendStream, recv: RecvStream) -> Self {
        let mut reader = FrameReader::<PageClientFrame>::new(recv, FrameCodec::PAGE_TO_SERVER);
        let first = soon(reader.next()).await.expect("the stream is good");
        let Some(FromPage::Open(open)) = first.and_then(|frame| frame.kind) else {
            panic!("it says first what it opens");
        };
        Self {
            open,
            writer: FrameWriter::new(send, FrameCodec::PAGE_TO_CLIENT),
            reader,
        }
    }

    /// Sends a frame. `false` when the client does not take it any more.
    pub async fn sends(&mut self, kind: Option<ToPage>) -> bool {
        soon(self.writer.send(&PageServerFrame { kind }))
            .await
            .is_ok()
    }

    pub async fn time(&mut self, time_ms: u64) {
        assert!(self.sends(Some(ToPage::PartyTimeMs(time_ms))).await);
    }

    pub async fn says(&mut self, len: usize) -> bool {
        let message = Bytes::from(vec![b'm'; len]);
        self.sends(Some(ToPage::Message(message))).await
    }

    /// Ends the page for this reason.
    pub async fn ends(mut self, reason: PageEndReason, retry_after_ms: u32) {
        let end = PageEnd {
            reason: reason.into(),
            retry_after_ms,
        };
        assert!(self.sends(Some(ToPage::End(end))).await);
        self.writer.stream_mut().finish().expect("finished");
        // It is on its way: nothing of it may be lost with the stream.
        let _ = soon(self.writer.stream_mut().acknowledged()).await;
    }

    pub fn resets(mut self, code: StreamResetCode) {
        self.writer.stream_mut().reset(code);
        self.reader.stream_mut().stop(code);
    }

    /// The next the page says; nothing when it ended its side.
    pub async fn hears(&mut self) -> Option<FromPage> {
        let frame = soon(self.reader.next()).await.expect("the stream is good");
        frame.map(|frame| frame.kind.expect("a kind"))
    }

    /// Whether the client gave the stream up.
    pub async fn is_left(&mut self) -> bool {
        loop {
            match soon(self.reader.next()).await {
                Ok(Some(_)) => {}
                Ok(None) => return false,
                Err(_) => return true,
            }
        }
    }
}

pub async fn next(page: &mut Page) -> PageEvent {
    soon(page.next()).await.expect("the page is not over")
}

/// The page is over for this reason, whatever it heard before.
pub async fn is_over(page: &mut Page, reason: PageOver) {
    loop {
        if let PageEvent::Over(over) = next(page).await {
            break assert_eq!(over, reason);
        }
    }
    assert_eq!(soon(page.next()).await, None);
}

/// Nobody asks for a page.
pub async fn nobody_asks(stage: &Stage) {
    let asked = tokio::time::timeout(A_WHILE, page_stream(&stage.peer.connection)).await;
    assert!(asked.is_err(), "a page is asked for");
}
