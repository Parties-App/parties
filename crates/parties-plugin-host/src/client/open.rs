//! An open page, for whoever shows it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use parties_plugin_api::page::{Action, Difference, Page, PageFault};
use parties_proto::plugins::page::PageError;
use parties_proto::v2::PageCredit;
use tokio::sync::Notify;

use super::desk::{Context, Desk, Input, Member, News};
use super::life::Life;
use super::{PageCode, PageHost, PartyTime, Sending, Sounding};
use crate::compiler::behind_voices;
use crate::limits::{MAX_PAGE_FAULTS, MAX_PAGE_MEMORY_MB, PAGE_PROCESSOR_PERCENT};
use crate::memory::Memory;
use crate::meter::{Count, lock};

/// What a page begins with.
pub struct PageStart {
    /// The compiled client part.
    pub code: PageCode,
    /// What the page is told first.
    pub context: Context,
    /// The time of the party.
    pub now: PartyTime,
    /// What all pages of this party send, which goes on when one is closed.
    pub sending: Sending,
    /// The sounds this page has had, which goes on when its code runs anew.
    pub sounding: Sounding,
}

/// Why a page is not opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// There are as many as there may be.
    #[error("too many pages of plugins are open")]
    TooMany,
    /// The system gives it no thread.
    #[error("the thread of the page does not start: {0}")]
    Thread(#[from] std::io::Error),
}

/// How a page ended.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PageEnd {
    /// Whoever held it let it go.
    #[error("the page was closed")]
    Closed,
    /// A call took longer than it may.
    #[error("the plugin does not answer")]
    NoAnswer,
    /// Its code broke off.
    #[error("the plugin broke off: {0}")]
    BrokeOff(String),
    /// Too many of its pages broke a rule. This is the last of them.
    #[error("{MAX_PAGE_FAULTS} pages of the plugin broke a rule, the last one so: {0}")]
    Faults(PageFault),
    /// Something is wrong with the host and not with the plugin.
    #[error("a fault of the program itself ended the page")]
    Host,
}

/// What a page takes of the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageUsage {
    /// Bytes of memory.
    pub memory: usize,
    /// The most it may have.
    pub memory_limit: usize,
    /// How long its code has run.
    pub processor: Duration,
}

/// What [`OpenPage::next`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// The page said something.
    News(News),
    /// It is over. Everything it said before was given out, and nothing of it
    /// runs or is kept any more.
    Ended(PageEnd),
}

/// What a page and its client share. Each holds the lock for a few steps in
/// memory and never while it waits.
pub(super) struct Shared {
    desk: Mutex<Desk>,
    /// Something waits for the page.
    pub(super) told: Notify,
    /// It is to end.
    pub(super) closing: Notify,
    /// It said something, or it is over.
    said: Notify,
}

impl Shared {
    pub(super) fn new(context: Context) -> Self {
        Self {
            desk: Mutex::new(Desk::new(context)),
            told: Notify::new(),
            closing: Notify::new(),
            said: Notify::new(),
        }
    }

    /// Something for the page.
    pub(super) fn tell<T>(&self, tell: impl FnOnce(&mut Desk) -> T) -> T {
        let answer = tell(&mut lock(&self.desk));
        self.told.notify_one();
        answer
    }

    /// Something of the page. The client is woken only when there is something
    /// for it: a page can ask as often as its time allows for what it is
    /// refused, and the time that takes the client is counted nowhere.
    pub(super) fn say<T>(&self, say: impl FnOnce(&mut Desk) -> T) -> T {
        let mut desk = lock(&self.desk);
        let answer = say(&mut desk);
        let is_heard = desk.has_news();
        drop(desk);
        if is_heard {
            self.said.notify_one();
        }
        answer
    }

    /// What the page hears next. It may be something the server is told of.
    pub(super) fn next(&self) -> Option<Input> {
        self.say(Desk::next)
    }

    fn close(&self) {
        lock(&self.desk).closed = true;
        self.closing.notify_one();
    }

    pub(super) fn is_closed(&self) -> bool {
        lock(&self.desk).closed
    }
}

/// Acts on a page for a person. It does not keep the page open.
#[derive(Clone)]
pub struct Hand(Arc<Shared>);

impl Hand {
    /// A person did something, as with [`OpenPage::act`]. A page that is over
    /// hears of nothing any more.
    pub fn act(&self, action: Action) -> bool {
        let is_open = |desk: &Desk| !desk.closed && desk.end.is_none();
        self.0.tell(|desk| is_open(desk) && desk.action(action))
    }
}

/// A page that is open. Dropping it closes it at once; its place among those
/// that are open is free again a moment later, or when
/// [`close`](Self::close) answers.
pub struct OpenPage {
    shared: Arc<Shared>,
    /// The page as whoever shows it has it.
    shown: Arc<Page>,
    memory: Arc<Memory>,
    /// Microseconds.
    ran: Arc<Count>,
}

impl PageHost {
    /// Opens a page.
    ///
    /// # Errors
    ///
    /// When there are too many already, or no thread. Whatever goes wrong
    /// later is told by [`OpenPage::next`].
    pub fn open(&self, start: PageStart) -> Result<OpenPage, OpenError> {
        let place = self.pages.reserve(1).ok_or(OpenError::TooMany)?;
        let memory = Arc::new(Memory::new(MAX_PAGE_MEMORY_MB as usize * 1024 * 1024));
        let share = self.machine.share(PAGE_PROCESSOR_PERCENT);
        let ran = share.ran();
        let shared = Arc::new(Shared::new(start.context));
        let life = Life {
            engine: self.engine.clone(),
            code: start.code,
            now: start.now,
            sending: start.sending,
            sounding: start.sounding,
            share,
            memory: Arc::clone(&memory),
            shared: Arc::clone(&shared),
        };
        let ending = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("plugin-page".into())
            .spawn(move || {
                behind_voices();
                // A fault of ours that a page finds ends the page and not the
                // program, whose other threads go on.
                let end = catch_unwind(AssertUnwindSafe(|| life.live()));
                // Whoever hears of the end is to find nothing of the page.
                drop(place);
                let end = end.unwrap_or(PageEnd::Host);
                ending.say(|desk| desk.end = Some(end));
            })?;
        Ok(OpenPage {
            shared,
            shown: Arc::default(),
            memory,
            ran,
        })
    }
}

impl OpenPage {
    /// Waits for something the page says, or for its end. What is not taken
    /// waits here, and never becomes more than its bounds: of the pages only the
    /// newest is kept.
    ///
    /// Nothing is lost when the answer is not waited for.
    pub async fn next(&mut self) -> Next {
        loop {
            let ((mut news, newest), end) = {
                let mut desk = lock(&self.shared.desk);
                (desk.news(), desk.end.clone())
            };
            if let Some(newest) = newest {
                let difference = Difference::between(&self.shown, &newest);
                self.shown = newest;
                news.page = (!difference.is_empty()).then_some(difference);
            }
            if news != News::default() {
                return Next::News(news);
            }
            if let Some(end) = end {
                return Next::Ended(end);
            }
            // What was said since then is remembered there.
            self.shared.said.notified().await;
        }
    }

    /// The page as it is after what [`next`](Self::next) gave.
    #[must_use]
    pub fn page(&self) -> &Page {
        &self.shown
    }

    /// The same, for whoever goes on having it when the next one is there.
    #[must_use]
    pub fn page_to_keep(&self) -> Arc<Page> {
        Arc::clone(&self.shown)
    }

    /// Something to act on the page with, for whoever does not hold it.
    #[must_use]
    pub fn hand(&self) -> Hand {
        Hand(Arc::clone(&self.shared))
    }

    /// Its place, the language or the look of the client changed.
    pub fn context(&self, context: Context) {
        self.shared.tell(|desk| desk.context(context));
    }

    /// The names of the members the page [names](Page::names). Those beyond
    /// the 2,000 a page may name are left out.
    pub fn members(&self, members: Vec<Member>) {
        self.shared.tell(|desk| desk.members(members));
    }

    /// A message of the server part.
    ///
    /// # Errors
    ///
    /// A [`PageError`]: it is longer than one may be, or the page has not taken
    /// what was sent before. The server does not keep the rules, and the page is
    /// to be closed.
    pub fn message(&self, data: &[u8]) -> Result<(), PageError> {
        self.shared.tell(|desk| desk.message(data))
    }

    /// The server part took what the page sent.
    ///
    /// # Errors
    ///
    /// [`PageError::NotSent`]: there was not so much.
    pub fn taken(&self, credit: PageCredit) -> Result<(), PageError> {
        self.shared.tell(|desk| desk.taken(credit))
    }

    /// A person did something. Whether the page will hear of it: it does not
    /// when it is no thing a person can do on the [page](Self::page) as it is
    /// ([`Page::takes`]), or when 64 others wait.
    pub fn act(&self, action: Action) -> bool {
        self.hand().act(action)
    }

    /// What the page takes of the machine.
    #[must_use]
    pub fn usage(&self) -> PageUsage {
        PageUsage {
            memory: self.memory.used(),
            memory_limit: self.memory.limit(),
            processor: Duration::from_micros(self.ran.get()),
        }
    }

    /// Closes the page and waits until nothing of it is left.
    pub async fn close(mut self) -> PageEnd {
        self.shared.close();
        loop {
            if let Next::Ended(end) = self.next().await {
                return end;
            }
        }
    }
}

impl Drop for OpenPage {
    fn drop(&mut self) {
        self.shared.close();
    }
}

#[cfg(test)]
mod tests;
