//! The open pages of plugins: the stream `0x05`
//! (`docs/architecture/21-plugins.md` section 6).
//!
//! The world decides who opens a page and when it ends; what goes over it does
//! not pass the world. A [`page`] keeps what waits, for its client and for the
//! plugin, and the [`book`] of a run knows its pages:
//!
//! ```text
//! client -> page -> the pace of the member, the room at the plugin -> the plugin
//! plugin -> its own pace -> book -> page -> the pace of the page -> client
//! ```
//!
//! Nothing of a page waits for another one, but that all pages together hold
//! no more than their [`budget`], and only so much may lie at plugins
//! ([`untaken`]). A client that is slow keeps what waits for it below its
//! bounds, or loses its page.

mod book;
mod budget;
mod page;
mod untaken;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
use parties_proto::codes::{CloseCode, StreamResetCode};
use parties_proto::frame::FrameCodec;
use parties_proto::ids::SessionId;
use parties_proto::limits::{
    MAX_OPEN_PAGES, MAX_PAGE_MESSAGE_LEN, MAX_PAGE_PICTURE_LEN, PAGE_FRAME_OVERHEAD,
    PAGE_TIME_EVERY, RateClass,
};
use parties_proto::plugins::page::check_open;
use parties_proto::prost::Message as _;
use parties_proto::v2::page_client_frame::Kind as FromClient;
use parties_proto::v2::page_server_frame::Kind as ToClient;
use parties_proto::v2::{OpenPage, PageClientFrame, PageEnd, PageEndReason, PageServerFrame};
use parties_transport::{FrameReader, FrameWriteError, FrameWriter, RecvStream, SendStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use self::budget::Budget;
use self::page::{Asked, Page, end_of};
use self::untaken::{Speakers, Way};
use crate::net::Shared;
use crate::net::command::{Command, HostAction};
use crate::net::limits::STREAM_HEADER_TIMEOUT;
use crate::net::outbox::Outbox;
use crate::net::pace::Pace;
use crate::net::rate::{Charge, RequestRates};
use crate::net::streams::reset;
use crate::plugins::{News, PageEar, PartyClock};
use crate::world::OpenedPage;

pub(super) use self::book::Book;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;

/// How fast a page gets what its plugin says, in bytes with what is around each
/// message, and how much of it at once. Beyond that it waits for the page.
const PAGE_LEN_A_SECOND: u64 = 128 * KIB;
const PAGE_LEN_AT_ONCE: u64 = 512 * KIB;

/// How fast a plugin speaks to all its pages together, and how much of it at
/// once. Beyond that the plugin waits.
const PLUGIN_LEN_A_SECOND: u64 = 4 * MIB;
const PLUGIN_LEN_AT_ONCE: u64 = 4 * MIB;

/// How fast a page gets pictures. The largest comes at once.
const PICTURE_LEN_A_SECOND: u64 = 128 * KIB;
const PICTURE_LEN_AT_ONCE: u64 = MAX_PAGE_PICTURE_LEN as u64;

/// The same for all pages of the server together.
const PICTURES_LEN_A_SECOND: u64 = 4 * MIB;
const PICTURES_LEN_AT_ONCE: u64 = 4 * MIB;

/// How often a page may ask for pictures at once. A client asks for 64, but a
/// network may keep them for some seconds and hand them over together.
const PICTURES_ASKED_AT_ONCE: u32 = 256;

/// How much waits for a page before it ends as too slow, and for how long.
const MAX_PAGE_WAITING: usize = 1024 * 1024;
const MAX_PAGE_DELAY: Duration = Duration::from_secs(30);

// What a plugin may say to a page at once waits there without ending it, even
// when nothing of it gets on its way.
const _: () = {
    let message = (MAX_PAGE_MESSAGE_LEN + PAGE_FRAME_OVERHEAD) as u64;
    assert!(PAGE_LEN_AT_ONCE + message <= MAX_PAGE_WAITING as u64);
};

/// How long a page that is over may take to hear why.
const END_LINGER: Duration = Duration::from_secs(5);

/// What the pages of a server have in common.
#[derive(Debug)]
pub(crate) struct AllPages {
    pub(super) clock: PartyClock,
    speakers: Speakers,
    pictures: Pace,
    budget: Arc<Budget>,
}

impl AllPages {
    /// `most` is how many bytes all pages hold together.
    pub(super) fn new(clock: PartyClock, most: usize) -> Self {
        Self {
            clock,
            speakers: Speakers::new(),
            pictures: Pace::of_bytes(PICTURES_LEN_A_SECOND, PICTURES_LEN_AT_ONCE),
            budget: Arc::new(Budget::new(most)),
        }
    }
}

/// The pages of one connection.
pub(crate) struct ConnectionPages {
    session: SessionId,
    open: Arc<Semaphore>,
}

impl ConnectionPages {
    pub(crate) fn new(session: SessionId) -> Self {
        Self {
            session,
            open: Arc::new(Semaphore::new(usize::try_from(MAX_OPEN_PAGES).unwrap_or(4))),
        }
    }
}

/// What a connection has for each of its pages.
pub(crate) struct Opening<'a> {
    pub shared: &'a Arc<Shared>,
    pub pages: &'a ConnectionPages,
    pub rates: &'a Mutex<RequestRates>,
    pub outbox: &'a Outbox,
}

/// Serves one stream of a page, from its first frame to its end.
pub(crate) async fn serve(opening: Opening<'_>, mut send: SendStream, mut recv: RecvStream) {
    let Ok(place) = Arc::clone(&opening.pages.open).try_acquire_owned() else {
        reset(&mut send, &mut recv, StreamResetCode::LimitExceeded);
        return;
    };
    let mut stream = Stream {
        reader: FrameReader::new(recv, FrameCodec::PAGE_TO_SERVER),
        writer: FrameWriter::new(send, FrameCodec::PAGE_TO_CLIENT),
    };
    let first = tokio::time::timeout(STREAM_HEADER_TIMEOUT, stream.reader.next()).await;
    let open = match first {
        Ok(Ok(Some(frame))) => match frame.kind {
            Some(FromClient::Open(open)) => open,
            _ => return stream.refuse(PageEndReason::Broken).await,
        },
        Ok(Ok(None)) | Err(_) => {
            stream.writer.stream_mut().reset(StreamResetCode::Malformed);
            return;
        }
        // The transport closed the connection, or the stream is gone.
        Ok(Err(_)) => return,
    };
    opening.open(stream, open, place).await;
}

impl Opening<'_> {
    async fn open(self, mut stream: Stream, open: OpenPage, place: OwnedSemaphorePermit) {
        let Self { shared, .. } = self;
        let charge = self
            .rates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .charge(RateClass::OpenPage, shared.now_us());
        match charge {
            Charge::Pass => {}
            Charge::Limited { retry_after_ms } => {
                shared.counters.rate_limited.fetch_add(1, Ordering::Relaxed);
                let end = PageEnd {
                    reason: PageEndReason::RateLimited.into(),
                    retry_after_ms,
                };
                return stream.end(vec![ToClient::End(end)]).await;
            }
            Charge::Close => return self.outbox.abort(CloseCode::RateLimited),
        }
        if check_open(&open).is_err() {
            return stream.refuse(PageEndReason::Broken).await;
        }
        let Some(plugins) = &shared.plugins else {
            return;
        };
        let session = self.pages.session;
        let page = Page::new(&plugins.pages.budget);
        let hears = Arc::clone(&page);
        let ear = move |plugin: &PluginId| {
            hears.is_of(plugin);
            PageEar::new(move |news| hears.hear(news))
        };
        let opened = ask(shared, |reply| {
            Box::new(move |world, now| {
                let (opened, outcome) = world.open_page(session, &open, ear, now);
                // A connection that is gone took its session with it.
                let _ = reply.send(opened);
                outcome
            })
        });
        let opened = match opened.await {
            Some(Ok(opened)) => opened,
            Some(Err(reason)) => return stream.refuse(reason).await,
            // The world has ended, and with it the server.
            None => return,
        };
        let way = plugins.pages.speakers.way(opened.user, &opened.plugin);
        let serving = Serving {
            shared,
            session,
            all: &plugins.pages,
            page: &page,
            opened: &opened,
            way,
        };
        serving.run(stream, place).await;
    }
}

/// An open page and what it goes by.
struct Serving<'a> {
    shared: &'a Arc<Shared>,
    session: SessionId,
    all: &'a AllPages,
    page: &'a Page,
    opened: &'a OpenedPage,
    way: Way,
}

impl Serving<'_> {
    /// Until the client closes the page, or something else ends it.
    async fn run(self, mut stream: Stream, place: OwnedSemaphorePermit) {
        let page = self.page;
        let end = tokio::select! {
            biased;
            reason = page.ended() => Some(reason),
            () = self.hand_on() => None,
            () = async {
                self.read(&mut stream.reader).await;
                page.is_silent();
                core::future::pending::<()>().await;
            } => None,
            () = async {
                // Nobody is there to read it: the page is closed.
                let _ = self.write(&mut stream.writer).await;
                page.is_silent();
                core::future::pending::<()>().await;
            } => None,
        };
        let (session, view) = (self.session, self.opened.view);
        let closed = ask(self.shared, |reply| {
            Box::new(move |world, now| {
                let outcome = world.page_closed(session, view, now);
                let _ = reply.send(());
                outcome
            })
        });
        // The plugin has heard of the end before the client does, and before
        // the client may open another.
        let _ = closed.await;
        drop(place);
        let last = page.last_frames(end);
        tokio::select! {
            // Others need what is still under way.
            () = page.was_cut() => stream.reset(),
            () = stream.end(last) => {}
        }
        page.cut();
    }

    /// Hands on what the client sends as fast as its member may. A plugin that
    /// has ended or lost the page takes nothing; the world says so to the page.
    async fn hand_on(&self) {
        while let Some(data) = self.way.next(self.page).await {
            let _ = self.opened.ear.hear(News::Said {
                view: self.opened.view,
                member: self.opened.user.0,
                data,
            });
        }
    }

    /// Reads until the client sends no more.
    async fn read(&self, reader: &mut FrameReader<PageClientFrame>) {
        while let Ok(Some(frame)) = reader.next().await {
            self.shared.traffic.add_in(frame.encoded_len());
            match self.page.take(frame.kind) {
                Ok(Asked::Nothing) => {}
                Ok(Asked::Picture(name)) => {
                    let _ = self.opened.ear.hear(News::Asked(self.opened.view, name));
                }
                Err(reason) => {
                    self.page.end(reason);
                    return;
                }
            }
        }
    }

    /// Writes what is for the client, for as long as it takes that. One that
    /// takes nothing keeps this waiting, and so the time is looked at here, too.
    async fn write(
        &self,
        writer: &mut FrameWriter<PageServerFrame>,
    ) -> Result<(), FrameWriteError> {
        let mut time = tokio::time::interval(PAGE_TIME_EVERY);
        time.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The time is what a page hears first. The tick that is due at once may come a
        // millisecond later, and a plugin that greets its pages is faster.
        let mut has_time = false;
        loop {
            let kind = tokio::select! {
                biased;
                _ = time.tick() => ToClient::PartyTimeMs(self.all.clock.now_ms()),
                next = self.page.next_for_client(&self.all.pictures), if has_time => next,
            };
            has_time = true;
            let frame = PageServerFrame { kind: Some(kind) };
            let written = tokio::time::timeout_at(self.page.write_by(), writer.send(&frame));
            let Ok(written) = written.await else {
                self.page.end(PageEndReason::TooSlow);
                return Ok(());
            };
            written?;
        }
    }
}

/// Asks the world something. `None` when it has ended.
async fn ask<T>(
    shared: &Shared,
    question: impl FnOnce(oneshot::Sender<T>) -> HostAction,
) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    let act = question(reply);
    shared.world.send(Command::Host { act }).await.ok()?;
    answer.await.ok()
}

/// The stream of a page.
struct Stream {
    reader: FrameReader<PageClientFrame>,
    writer: FrameWriter<PageServerFrame>,
}

impl Stream {
    async fn refuse(mut self, reason: PageEndReason) {
        self.end(vec![end_of(reason)]).await;
    }

    /// The last the client hears. One that does not take that in time finds the
    /// stream reset.
    async fn end(&mut self, last: Vec<ToClient>) {
        let deadline = Instant::now() + END_LINGER;
        let told = async {
            // What was cut short goes on first.
            self.writer.flush().await?;
            for kind in last {
                let frame = PageServerFrame { kind: Some(kind) };
                self.writer.send(&frame).await?;
            }
            let stream = self.writer.stream_mut();
            stream.finish()?;
            stream.acknowledged().await?;
            Ok::<_, FrameWriteError>(())
        };
        if !matches!(tokio::time::timeout_at(deadline, told).await, Ok(Ok(()))) {
            self.reset();
        }
    }

    /// Lets go of what the client has not got.
    fn reset(&mut self) {
        self.writer.stream_mut().reset(StreamResetCode::Cancelled);
    }
}

#[cfg(test)]
mod tests;
