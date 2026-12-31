//! What waits between the reader of a page and its stream.
//!
//! The reader is anywhere, the stream has a task of its own, and neither waits
//! for the other or for the session: what one leaves here the other takes. All
//! of it is plain data under one lock that is never held for longer than it
//! takes to move a message.
//!
//! What there is belongs to one stream, and goes when the next one opens. Words
//! of a stream that is not the current one any more change nothing.

use core::mem::size_of;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_proto::bytes::Bytes;
use parties_proto::limits::{
    MAX_PAGE_MESSAGE_LEN, MAX_PAGE_REQUEST_LEN, PAGE_PICTURE_PART_LEN, PAGE_PICTURE_WINDOW,
    PAGE_WINDOW,
};
use parties_proto::plugins::page::{PageError, Took, UnderWay, Untaken, check_picture_name, cost};
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_proto::v2::{PageCredit, PagePicture};
use tokio::sync::{Notify, watch};
use tokio::time::{Duration, Instant, sleep_until};

use super::pictures::Pictures;
use super::{NotSent, Pace, PageEvent, PageOver, PageState};

/// Where the reader of a page and its stream meet.
pub(crate) struct Desk {
    plain: Mutex<Plain>,
    /// The reader has something to take.
    to_reader: Notify,
    /// The stream has something to write.
    to_stream: Notify,
    /// Nobody wants the stream any more.
    closed: watch::Sender<bool>,
    /// The state changed, or the page was closed: the session looks.
    to_session: Arc<Notify>,
    /// How often the pages of the session say something, all together.
    messages: Arc<Mutex<Pace>>,
}

struct Plain {
    state: PageState,
    /// The number of the current stream.
    stream: u64,
    /// Since when it is open.
    since: Option<Instant>,
    /// The reader was not told yet that the page began.
    begins: bool,
    over_told: bool,
    lane: Lane,
}

/// What belongs to one stream.
#[derive(Default)]
struct Lane {
    arrived: VecDeque<Arrived>,
    under_way: UnderWay,
    took: Took,
    /// What the server was not told yet of what was taken.
    credit: u32,
    pictures: Pictures,
    messages: VecDeque<Bytes>,
    untaken: Untaken,
    /// The length of the last message that was refused for now.
    refused: Option<usize>,
}

enum Arrived {
    Message(Bytes),
    Part(PagePicture),
}

// What an arrival takes beside its bytes, twice at most what is counted for it.
const _: () = assert!(size_of::<Arrived>() <= 2 * parties_proto::limits::PAGE_FRAME_OVERHEAD);

/// What the stream of a page does next.
#[derive(Debug, PartialEq)]
pub(crate) enum ToWrite {
    Frame(ToServer),
    /// Nothing until the desk says so, or before this time.
    Nothing(Option<Instant>),
    /// The page is over and everything is written.
    End,
}

/// What a reader gets.
enum ToRead {
    Event(PageEvent),
    /// Nothing before something happens, or before this time.
    Nothing(Option<Instant>),
    /// The page is over, and it was told.
    End,
}

impl Desk {
    pub fn new(messages: Arc<Mutex<Pace>>, to_session: Arc<Notify>) -> Self {
        Self {
            plain: Mutex::new(Plain {
                state: PageState::Opening,
                stream: 0,
                since: None,
                begins: false,
                over_told: false,
                lane: Lane::default(),
            }),
            to_reader: Notify::new(),
            to_stream: Notify::new(),
            closed: watch::Sender::new(false),
            to_session,
            messages,
        }
    }

    // ------------------------------------------------------------- the reader

    pub fn state(&self) -> PageState {
        self.plain().state
    }

    pub fn send(&self, message: &[u8]) -> Result<(), NotSent> {
        if message.len() > MAX_PAGE_REQUEST_LEN {
            return Err(NotSent::TooLong);
        }
        let mut plain = self.open_plain()?;
        let lane = &mut plain.lane;
        if !lane.untaken.has_room(message.len()) {
            lane.refused = Some(message.len());
            return Err(NotSent::NoRoom);
        }
        if self.pace().take(Instant::now()).is_err() {
            lane.refused = Some(message.len());
            return Err(NotSent::TooOften);
        }
        let message = lane.untaken.keep(message).map_err(|_| NotSent::NoRoom)?;
        lane.messages.push_back(message.into());
        self.to_stream.notify_one();
        Ok(())
    }

    pub fn ask_picture(&self, name: &str) -> Result<(), NotSent> {
        check_picture_name(name).map_err(|_| NotSent::PictureName)?;
        self.open_plain()?.lane.pictures.want(name);
        self.to_stream.notify_one();
        Ok(())
    }

    /// What there is, for a page whose reader knows that it is open.
    fn open_plain(&self) -> Result<MutexGuard<'_, Plain>, NotSent> {
        let plain = self.plain();
        if plain.state == PageState::Open && !plain.begins {
            Ok(plain)
        } else {
            Err(NotSent::NotOpen)
        }
    }

    /// The next event. Cancel-safe: an event is taken out only to be returned.
    pub async fn next(&self) -> Option<PageEvent> {
        loop {
            let until = match self.to_read() {
                ToRead::Event(event) => return Some(event),
                ToRead::End => return None,
                ToRead::Nothing(until) => until,
            };
            told(&self.to_reader, until).await;
        }
    }

    fn to_read(&self) -> ToRead {
        let mut plain = self.plain();
        if core::mem::take(&mut plain.begins) {
            return ToRead::Event(PageEvent::Began);
        }
        let mut until = None;
        // Before what the plugin says: one that says much would keep the page
        // from answering.
        if let Some(len) = plain
            .lane
            .refused
            .filter(|_| plain.state == PageState::Open)
            && plain.lane.untaken.has_room(len)
        {
            let now = Instant::now();
            let next = self.pace().next_at(now);
            if next <= now {
                plain.lane.refused = None;
                return ToRead::Event(PageEvent::Room);
            }
            until = Some(next);
        }
        while let Some(arrived) = plain.lane.arrived.pop_front() {
            match self.take(&mut plain.lane, arrived) {
                Ok(Some(event)) => return ToRead::Event(event),
                Ok(None) => {}
                Err(_) => {
                    plain.lane.arrived.clear();
                    self.ends(&mut plain, PageOver::ServerFault);
                    self.to_session.notify_one();
                }
            }
        }
        let PageState::Over(over) = plain.state else {
            return ToRead::Nothing(until);
        };
        if core::mem::replace(&mut plain.over_told, true) {
            return ToRead::End;
        }
        ToRead::Event(PageEvent::Over(over))
    }

    /// The reader takes this: the server may send as much more.
    fn take(&self, lane: &mut Lane, arrived: Arrived) -> Result<Option<PageEvent>, PageError> {
        let (len, event) = match arrived {
            Arrived::Message(message) => (message.len(), Some(PageEvent::Message(message))),
            Arrived::Part(part) => {
                let picture = lane.pictures.add(&part)?;
                (part.data.len(), picture.map(PageEvent::Picture))
            }
        };
        if let Some(taken) = lane.took.take(cost(len))
            && lane.under_way.take(taken).is_ok()
        {
            lane.credit = lane.credit.saturating_add(taken);
            self.to_stream.notify_one();
        }
        Ok(event)
    }

    /// Nobody reads the page any more.
    pub fn close(&self) {
        let mut plain = self.plain();
        self.ends(&mut plain, PageOver::Closed);
        plain.lane.arrived = VecDeque::new();
        plain.lane.pictures = Pictures::default();
        self.to_session.notify_one();
    }

    // ------------------------------------------------------------ the session

    /// The page is asked for. The number is that of the stream it gets.
    pub fn ask(&self) -> u64 {
        self.without_stream(PageState::Opening)
    }

    /// There is no stream, and the page waits for its plugin.
    pub fn wait(&self) {
        self.without_stream(PageState::Waiting);
    }

    /// The stream there was is not the page's any more. A page that is over
    /// stays so: whoever had it may drop it at any moment, and the session
    /// finds out after what it is doing now.
    fn without_stream(&self, state: PageState) -> u64 {
        let mut plain = self.plain();
        if !matches!(plain.state, PageState::Over(_)) {
            plain.stream += 1;
            plain.since = None;
            plain.state = state;
        }
        plain.stream
    }

    /// How long the page has been open on its stream. `None` when that did not
    /// open.
    pub fn lasted(&self) -> Option<Duration> {
        self.plain().since.map(|since| since.elapsed())
    }

    /// The page is over. What the plugin said until now is still read, and what
    /// was said to it still sent.
    pub fn over(&self, over: PageOver) {
        self.ends(&mut self.plain(), over);
    }

    fn ends(&self, plain: &mut Plain, over: PageOver) {
        if !matches!(plain.state, PageState::Over(_)) {
            plain.state = PageState::Over(over);
            self.closed.send_replace(true);
            self.to_stream.notify_one();
            self.to_reader.notify_one();
        }
    }

    // ------------------------------------------------------------- the stream

    /// Resolves once nobody wants the stream any more.
    pub async fn closed(&self) {
        // It never fails: the desk has the sender.
        let _ = self.closed.subscribe().wait_for(|closed| *closed).await;
    }

    /// The server says that the page is open.
    pub fn opened(&self, stream: u64) {
        if let Some(mut plain) = self.current(stream) {
            plain.state = PageState::Open;
            plain.since = Some(Instant::now());
            plain.begins = true;
            plain.lane = Lane::default();
            self.to_reader.notify_one();
            self.to_session.notify_one();
        }
    }

    /// A message of the plugin.
    pub fn message(&self, stream: u64, message: &Bytes) -> Result<(), PageError> {
        if message.len() > MAX_PAGE_MESSAGE_LEN {
            return Err(PageError::TooLong);
        }
        self.arrive(stream, message.len(), PAGE_WINDOW, || {
            Arrived::Message(Bytes::copy_from_slice(message))
        })
    }

    /// A part of a picture.
    pub fn part(&self, stream: u64, part: &PagePicture) -> Result<(), PageError> {
        if part.data.len() > PAGE_PICTURE_PART_LEN {
            return Err(PageError::PictureParts);
        }
        // Only the first part of a picture has its name.
        if !part.name.is_empty() {
            check_picture_name(&part.name)?;
        }
        self.arrive(stream, part.data.len(), PAGE_PICTURE_WINDOW, || {
            Arrived::Part(PagePicture {
                name: part.name.as_str().to_owned(),
                len: part.len,
                data: Bytes::copy_from_slice(&part.data),
            })
        })
    }

    /// Keeps what arrived. The copy is made because it is a piece of what was
    /// read, and would keep all of that.
    fn arrive(
        &self,
        stream: u64,
        len: usize,
        window: usize,
        copy: impl FnOnce() -> Arrived,
    ) -> Result<(), PageError> {
        let Some(mut plain) = self.current(stream) else {
            return Ok(());
        };
        let lane = &mut plain.lane;
        if !lane.under_way.has_room(cost(len), window) {
            return Err(PageError::NoRoom);
        }
        lane.under_way.send(cost(len));
        lane.arrived.push_back(copy());
        self.to_reader.notify_one();
        Ok(())
    }

    /// The plugin took some of what was sent.
    pub fn taken(&self, stream: u64, taken: PageCredit) -> Result<(), PageError> {
        let Some(mut plain) = self.current(stream) else {
            return Ok(());
        };
        plain.lane.untaken.take(taken)?;
        self.to_reader.notify_one();
        Ok(())
    }

    /// What the stream writes next. How much was taken goes first, for the
    /// server waits for it.
    pub fn to_write(&self, stream: u64) -> ToWrite {
        let mut plain = self.plain();
        if plain.stream != stream {
            return ToWrite::End;
        }
        let is_over = matches!(plain.state, PageState::Over(_));
        let lane = &mut plain.lane;
        if lane.credit > 0 && !is_over {
            return ToWrite::Frame(ToServer::Taken(core::mem::take(&mut lane.credit)));
        }
        // Nobody waits for a picture any more when the page is over.
        let next = lane.pictures.next(Instant::now());
        let until = match next {
            Ok(Some(name)) if !is_over => return ToWrite::Frame(ToServer::Picture(name)),
            Ok(_) => None,
            Err(at) => Some(at),
        };
        match lane.messages.pop_front() {
            Some(message) => ToWrite::Frame(ToServer::Message(message)),
            None if is_over => ToWrite::End,
            None => ToWrite::Nothing(until),
        }
    }

    /// Resolves once there may be something to write, at this time at the
    /// latest. One task waits for it.
    pub async fn writes(&self, until: Option<Instant>) {
        told(&self.to_stream, until).await;
    }

    /// What there is, for the current stream of a page that is not over.
    fn current(&self, stream: u64) -> Option<MutexGuard<'_, Plain>> {
        let plain = self.plain();
        let is_current = plain.stream == stream && !matches!(plain.state, PageState::Over(_));
        is_current.then_some(plain)
    }

    /// Plain data that is whole between two calls, after a panic too.
    fn plain(&self) -> MutexGuard<'_, Plain> {
        self.plain.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pace(&self) -> MutexGuard<'_, Pace> {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Resolves when somebody says so, or at this time.
async fn told(by: &Notify, until: Option<Instant>) {
    tokio::select! {
        () = by.notified() => {}
        () = sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => {}
    }
}

#[cfg(test)]
mod tests;
