//! The open pages of a session (`docs/architecture/21-plugins.md` section 6):
//! which there are, which of them is asked for when, and what becomes of one
//! whose stream ended.
//!
//! The session decides, and carries nothing: each stream has a task of its own
//! ([`stream`]) that leaves what arrives at the desk of the page
//! ([`crate::page`]). A page that pours, or that nobody reads, is not seen here.

mod stream;

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use parties_proto::limits::{PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE, RATE_OPEN_PAGE};
use parties_proto::plugins::page::check_open;
use parties_proto::v2::event::Body;
use parties_proto::v2::{self, OpenPage};
use parties_transport::Connection;
use tokio::sync::{Notify, Semaphore, oneshot};
use tokio::task::JoinSet;

use self::stream::{Asked, Line};
use super::task::SessionTask;
use super::{Command, SessionHandle};
#[cfg(feature = "run-plugins")]
use crate::engine::Shared;
use crate::limits::MAX_OPEN_PAGES;
use crate::page::{
    Desk, Known, Life, Next, OpenPageError, Pace, Page, PageId, PageOver, PageState, PageView,
    StreamEnd,
};
use crate::state::{Change, Row, SessionState};

/// What a caller wants with a page.
pub(crate) enum PageCommand {
    Open {
        open: OpenPage,
        reply: oneshot::Sender<Result<Page, OpenPageError>>,
    },
    Close(PageId),
}

/// The pages of a session.
pub(crate) struct Pages {
    /// The number of the last one.
    last: u64,
    open: BTreeMap<PageId, OpenedPage>,
    /// How often they say something. It outlives the connections, as the
    /// server counts it for the member.
    messages: Arc<Mutex<Pace>>,
    line: Option<Line>,
    /// The streams of this connection, also of pages that were closed. No more
    /// than the server allows have a stream; one that was closed before it had
    /// its turn ends at once.
    streams: JoinSet<(PageId, Option<StreamEnd>)>,
    /// A desk has news for the session.
    news: Arc<Notify>,
}

struct OpenedPage {
    open: OpenPage,
    desk: Arc<Desk>,
    life: Life,
    /// The plugin of its activity, once the activity was seen.
    plugin: Option<String>,
    /// How often the session heard that this plugin runs.
    news: u64,
}

impl OpenedPage {
    fn known(&self, state: &SessionState) -> Known {
        let running = &state.plugins.running;
        let plugin = self.plugin.as_ref();
        Known {
            runs: plugin.is_some_and(|plugin| running.contains_key(plugin)),
            news: self.news,
        }
    }
}

impl SessionHandle {
    /// Opens a page of a running activity, in this language (a tag of BCP 47).
    /// It returns without waiting for the server: how the page stands is in the
    /// state of the session ([`Plugins::pages`](crate::Plugins::pages)) when it
    /// does, and what the page hears is at the page itself.
    ///
    /// The activity need not be in the state yet: the server knows.
    ///
    /// # Errors
    ///
    /// [`OpenPageError`], without asking the server.
    pub async fn open_page(&self, activity_id: u64, language: &str) -> Result<Page, OpenPageError> {
        let language = language.to_owned();
        let open = OpenPage {
            activity_id,
            language,
        };
        check_open(&open).map_err(|_| OpenPageError::Language)?;
        let (reply, answer) = oneshot::channel();
        let command = Command::Page(PageCommand::Open { open, reply });
        let sent = self.commands.send(command).await;
        sent.map_err(|_| OpenPageError::NoSuchSession)?;
        answer.await.map_err(|_| OpenPageError::NoSuchSession)?
    }

    /// The engine of the session, while it is there.
    #[cfg(feature = "run-plugins")]
    pub(crate) fn engine(&self) -> Option<Arc<Shared>> {
        self.shared.upgrade()
    }

    /// Closes a page, whoever has it. What was sent on it before is still
    /// handed over.
    pub async fn close_page(&self, page: PageId) {
        self.tell(Command::Page(PageCommand::Close(page))).await;
    }
}

impl Pages {
    pub fn new() -> Self {
        let messages = Pace::new(PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE);
        Self {
            last: 0,
            open: BTreeMap::new(),
            messages: Arc::new(Mutex::new(messages)),
            line: None,
            streams: JoinSet::new(),
            news: Arc::default(),
        }
    }

    /// Resolves when something happened to a page.
    pub async fn changed(&mut self) -> PageNews {
        tokio::select! {
            () = self.news.notified() => PageNews::Desk,
            Some(ended) = self.streams.join_next(), if !self.streams.is_empty() => {
                // None is aborted while the session waits for it here.
                ended.map_or(PageNews::Desk, |(page, ended)| PageNews::Stream(page, ended))
            }
        }
    }

    /// Asks the server for a page, or waits with it.
    fn follow(&mut self, id: PageId, next: Next, state: &SessionState) -> Option<PageOver> {
        let page = self.open.get(&id)?;
        let wait = match next {
            Next::Ask(wait) => wait,
            Next::Wait => {
                page.desk.wait();
                return None;
            }
            Next::Over(over) => return Some(over),
        };
        let stream = page.desk.ask();
        // Without a connection the page is asked for on the next one.
        if let Some(line) = self.line.clone() {
            let asked = Asked {
                line,
                desk: Arc::clone(&page.desk),
                stream,
                open: page.open.clone(),
                wait,
                clock: state.plugins.time.clone(),
            };
            self.streams.spawn(async move { (id, asked.run().await) });
        }
        None
    }
}

/// What the session heard of its pages.
pub(crate) enum PageNews {
    /// One opened or was closed: its desk says which.
    Desk,
    /// The stream of one ended.
    Stream(PageId, Option<StreamEnd>),
}

impl SessionTask {
    pub(super) fn page_command(&mut self, command: PageCommand) {
        match command {
            PageCommand::Open { open, reply } => {
                let opened = self.open_page(open);
                // The state says so before the caller hears.
                self.publish();
                // Whoever asked may be gone: the page is then dropped, and so
                // closed.
                let _ = reply.send(opened);
            }
            PageCommand::Close(id) => self.page_over(id, PageOver::Closed),
        }
    }

    fn open_page(&mut self, open: OpenPage) -> Result<Page, OpenPageError> {
        self.pages_look();
        if self.pages.line.is_none() {
            return Err(OpenPageError::NotConnected);
        }
        if !self.state.plugins.offered {
            return Err(OpenPageError::NotOffered);
        }
        if self.pages.open.len() >= MAX_OPEN_PAGES {
            return Err(OpenPageError::TooMany);
        }
        self.pages.last += 1;
        let id = PageId(self.pages.last);
        let messages = Arc::clone(&self.pages.messages);
        let desk = Arc::new(Desk::new(messages, Arc::clone(&self.pages.news)));
        let page = Page::new(id, open.activity_id, Arc::clone(&desk));
        let activity = self.state.plugins.activities.get(open.activity_id);
        let mut opened = OpenedPage {
            plugin: activity.map(|activity| activity.plugin_id.clone()),
            open,
            desk,
            life: Life::default(),
            news: 0,
        };
        let next = opened.life.asked(opened.known(&self.state));
        self.pages.open.insert(id, opened);
        self.page_follows(id, next);
        self.pages_look();
        Ok(page)
    }

    /// A page was closed, or opened, or its stream ended.
    pub(super) fn page_news(&mut self, news: PageNews) {
        // What a desk says is looked at after every input.
        let PageNews::Stream(id, Some(end)) = news else {
            return;
        };
        let Some(page) = self.pages.open.get_mut(&id) else {
            return;
        };
        if matches!(page.desk.state(), PageState::Over(_)) {
            return;
        }
        let known = page.known(&self.state);
        let next = page.life.ended(&end, page.desk.lasted(), known);
        self.page_follows(id, next);
    }

    fn page_follows(&mut self, id: PageId, next: Next) {
        if let Some(over) = self.pages.follow(id, next, &self.state) {
            self.page_over(id, over);
        }
    }

    /// The page leaves, and says why.
    fn page_over(&mut self, id: PageId, over: PageOver) {
        let Some(page) = self.pages.open.remove(&id) else {
            return;
        };
        page.desk.over(over);
        // It may have been over already, for a reason of its own.
        let reason = match page.desk.state() {
            PageState::Over(reason) => reason,
            _ => over,
        };
        self.state.plugins.pages.remove(id);
        self.batch.push(Change::Page(Row::Removed(id)));
        self.batch.push(Change::PageOver {
            page: id,
            activity_id: page.open.activity_id,
            reason,
        });
    }

    /// Looks at every page after an input: whether it was closed, whether its
    /// activity is still there, whether its plugin runs again, and how it
    /// stands. There are few of them.
    pub(super) fn pages_look(&mut self) {
        let ids: Vec<PageId> = self.pages.open.keys().copied().collect();
        for id in ids {
            self.page_activity(id);
            self.page_row(id);
        }
    }

    fn page_activity(&mut self, id: PageId) {
        let Some(page) = self.pages.open.get_mut(&id) else {
            return;
        };
        let activity = self.state.plugins.activities.get(page.open.activity_id);
        match (activity, &page.plugin) {
            (Some(activity), None) => {
                page.plugin = Some(activity.plugin_id.clone());
                page.news += 1;
            }
            // It was there and is not any more. Whether a page that has a
            // stream is over is for the stream to say: it may know more than
            // the state, or less.
            (None, Some(_)) if page.desk.state() == PageState::Waiting => {
                return self.page_over(id, PageOver::Ended);
            }
            _ => {}
        }
        let known = page.known(&self.state);
        let is_waiting = page.desk.state() == PageState::Waiting && self.pages.line.is_some();
        if is_waiting && let Some(next) = page.life.waits(known) {
            self.page_follows(id, next);
        }
    }

    /// Brings the row of a page in line with its desk.
    fn page_row(&mut self, id: PageId) {
        let Some(page) = self.pages.open.get(&id) else {
            return;
        };
        let state = page.desk.state();
        if let PageState::Over(over) = state {
            return self.page_over(id, over);
        }
        let view = PageView {
            activity_id: page.open.activity_id,
            state,
        };
        // There is room for as many as may be open.
        if let Ok(Some(row)) = self.state.plugins.pages.upsert(id, view) {
            self.batch.push(Change::Page(Row::Upserted(id, row)));
        }
    }

    /// What an event says beside what it changes in the state: the time of the
    /// server, and that a plugin runs. The server says that again when nothing
    /// of the plugin changed but its run.
    pub(super) fn pages_hear(&mut self, event: &v2::Event, round_trip: Duration) {
        let time = match &event.body {
            Some(Body::ActivityStarted(started)) => started.party_time_ms,
            Some(Body::ActivityUpdated(updated)) => updated.party_time_ms,
            Some(Body::PluginChanged(changed)) => {
                let plugin = changed.plugin.as_ref().map(|plugin| &plugin.id);
                let pages = self.pages.open.values_mut();
                for page in pages.filter(|page| page.plugin.as_ref() == plugin) {
                    page.news += 1;
                }
                return;
            }
            _ => return,
        };
        self.state.plugins.time.heard(time, round_trip);
    }

    /// The session is on a new connection, and its state is what the server
    /// says there.
    pub(super) fn pages_connected(&mut self, connection: &Connection) {
        self.pages.line = Some(Line {
            connection: connection.clone(),
            places: Arc::new(Semaphore::new(MAX_OPEN_PAGES)),
            opens: Arc::new(Mutex::new(Pace::of(RATE_OPEN_PAGE))),
        });
        let ids: Vec<PageId> = self.pages.open.keys().copied().collect();
        for id in ids {
            let Some(page) = self.pages.open.get_mut(&id) else {
                continue;
            };
            let activities = &self.state.plugins.activities;
            let Some(activity) = activities.get(page.open.activity_id) else {
                self.page_over(id, PageOver::Ended);
                continue;
            };
            page.plugin = Some(activity.plugin_id.clone());
            page.news += 1;
            let next = page.life.connected(page.known(&self.state));
            self.page_follows(id, next);
        }
    }

    /// The connection is over, and every stream with it. The pages stay, for
    /// the next one.
    pub(super) fn pages_disconnected(&mut self) {
        self.pages.line = None;
        self.pages.streams = JoinSet::new();
        for page in self.pages.open.values_mut() {
            page.life.disconnected(page.desk.lasted());
            page.desk.ask();
        }
        self.pages_look();
    }

    /// The session is over for good, or for as long as nobody asks it to come
    /// back.
    pub(super) fn pages_left(&mut self) {
        let ids: Vec<PageId> = self.pages.open.keys().copied().collect();
        for id in ids {
            self.page_over(id, PageOver::Left);
        }
    }
}
