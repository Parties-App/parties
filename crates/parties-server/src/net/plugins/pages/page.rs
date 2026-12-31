//! What waits at one open page, for its client and for the plugin. It knows no
//! socket: whoever serves the page takes from here what may go on.

mod state;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_plugin_api::manifest::PluginId;
use parties_proto::bytes::Bytes;
use parties_proto::limits::{
    PAGE_FRAMES_A_SECOND, PAGE_FRAMES_AT_ONCE, PAGE_PICTURES_ASKED_A_SECOND,
};
use parties_proto::plugins::page::{check_picture_name, cost};
use parties_proto::v2::page_client_frame::Kind as FromClient;
use parties_proto::v2::page_server_frame::Kind as ToClient;
use parties_proto::v2::{PageCredit, PageEnd, PageEndReason};
use tokio::sync::Notify;
use tokio::time::Instant;

use self::state::{Next, NoRoom, Paces, State};
use super::budget::{Budget, Held, Share};
use super::{
    MAX_PAGE_DELAY, MAX_PAGE_WAITING, PAGE_LEN_A_SECOND, PAGE_LEN_AT_ONCE, PICTURE_LEN_A_SECOND,
    PICTURE_LEN_AT_ONCE, PICTURES_ASKED_AT_ONCE,
};
use crate::net::pace::Pace;
use crate::plugins::PageNews;

/// One open page.
#[derive(Debug)]
pub(super) struct Page {
    state: Mutex<State>,
    /// Something may go to the client.
    to_client: Notify,
    /// Something may go to the plugin.
    to_plugin: Notify,
    has_ended: Notify,
    /// What it still has is needed elsewhere.
    is_cut: Notify,
    /// What it takes before it keeps anything.
    share: Share,
    /// How fast it gets messages.
    messages: Pace,
    /// How fast it gets pictures.
    pictures: Pace,
    /// How often it asks for one.
    asks: Pace,
    /// How many frames of any other kind it sends.
    frames: Pace,
}

/// The frame that says why there is no page, or no longer.
pub(super) fn end_of(reason: PageEndReason) -> ToClient {
    ToClient::End(PageEnd {
        reason: reason.into(),
        retry_after_ms: 0,
    })
}

/// What a frame of the client leads to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Asked {
    Nothing,
    /// The page wants to know of this picture.
    Picture(String),
}

/// A message on its way to the plugin.
#[derive(Debug)]
pub(super) struct FromPage {
    pub data: Vec<u8>,
    /// It counts until the plugin has it.
    pub held: Option<Held>,
}

impl Page {
    pub fn new(budget: &Arc<Budget>) -> Arc<Self> {
        Arc::new_cyclic(|page| Self {
            state: Mutex::default(),
            to_client: Notify::new(),
            to_plugin: Notify::new(),
            has_ended: Notify::new(),
            is_cut: Notify::new(),
            share: Share::new(budget, page.clone()),
            messages: Pace::of_bytes(PAGE_LEN_A_SECOND, PAGE_LEN_AT_ONCE),
            pictures: Pace::of_bytes(PICTURE_LEN_A_SECOND, PICTURE_LEN_AT_ONCE),
            asks: Pace::of_turns(PAGE_PICTURES_ASKED_A_SECOND, PICTURES_ASKED_AT_ONCE),
            frames: Pace::of_turns(PAGE_FRAMES_A_SECOND, PAGE_FRAMES_AT_ONCE),
        })
    }

    /// Whose page it is. Nothing is told to it before.
    pub fn is_of(&self, plugin: &PluginId) {
        self.share.is_of(plugin);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Something happened to the page. Waits for nobody.
    pub fn hear(&self, news: PageNews) {
        let mut state = self.state();
        if state.end.is_some() {
            return;
        }
        match news {
            PageNews::Message(data) => {
                let fits = state.waiting + cost(data.len()) <= MAX_PAGE_WAITING;
                // Nothing of the page is locked while others make room for it.
                drop(state);
                if !fits || !self.keep(data) {
                    self.end(PageEndReason::TooSlow);
                }
                return;
            }
            PageNews::Taken(bytes) => {
                let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
                let taken = PageCredit { messages: 1, bytes };
                // It is what the client sent, so it was counted.
                if state.untaken.take(taken).is_ok() {
                    state.credit.messages += 1;
                    state.credit.bytes += bytes;
                }
            }
            PageNews::Picture(name, picture) => state.picture(name, picture),
            PageNews::Ended(reason) => {
                drop(state);
                self.end(reason);
                return;
            }
        }
        drop(state);
        self.to_client.notify_one();
    }

    /// Keeps a message for the client, one that may wait here. Whether there is
    /// room for it among all pages.
    fn keep(&self, data: Bytes) -> bool {
        let cost = cost(data.len());
        let Some(held) = self.share.take(cost) else {
            return false;
        };
        let mut state = self.state();
        if state.end.is_none() {
            state.waiting += cost;
            state.messages.push_back((data, Instant::now()));
            state.hold(Some(held));
            drop(state);
            self.to_client.notify_one();
        }
        true
    }

    /// The page is over: the first reason counts, and whether this is it comes
    /// back. Only what the plugin said before still goes to the client.
    pub fn end(&self, reason: PageEndReason) -> bool {
        let mut state = self.state();
        if state.end.is_some() {
            return false;
        }
        let mut before = core::mem::take(&mut *state);
        if matches!(reason, PageEndReason::TooSlow | PageEndReason::Broken) {
            before.messages.clear();
            before.waiting = 0;
        }
        let still = before.waiting + before.under_way.len();
        if let Some(held) = &mut before.held {
            held.give_back(held.len().saturating_sub(still));
        }
        *state = State {
            end: Some(reason),
            held: before.held,
            messages: before.messages,
            waiting: before.waiting,
            under_way: before.under_way,
            ..State::default()
        };
        drop(state);
        self.has_ended.notify_one();
        true
    }

    /// What this page holds is needed for others. It is over, and hears why if
    /// what is under way to it may stay. If not, it is cut off.
    pub fn make_room(&self) {
        if !self.end(PageEndReason::TooSlow) {
            self.cut();
        }
    }

    /// Nothing of this page counts any more: whoever serves it lets go of what
    /// is under way at once.
    pub fn cut(&self) {
        let mut state = self.state();
        state.messages.clear();
        state.waiting = 0;
        state.held = None;
        state.part_held = None;
        drop(state);
        self.is_cut.notify_one();
    }

    /// Waits until it is cut off.
    pub async fn was_cut(&self) {
        self.is_cut.notified().await;
    }

    /// What the plugin said before the end and the client has not got, as far
    /// as there is room for it, and then the reason, if there is one to tell.
    pub fn last_frames(&self, end: Option<PageEndReason>) -> Vec<ToClient> {
        let mut state = self.state();
        let mut last = Vec::new();
        while let Some(data) = state.next_message() {
            last.push(ToClient::Message(data));
        }
        last.extend(end.map(end_of));
        last
    }

    /// Waits until it is over.
    pub async fn ended(&self) -> PageEndReason {
        loop {
            let end = self.state().end;
            if let Some(reason) = end {
                return reason;
            }
            self.has_ended.notified().await;
        }
    }

    // ------------------------------------------------------------------
    // From the client
    // ------------------------------------------------------------------

    /// A frame of the client. An error is why it is over, mostly because it
    /// broke a rule. No frame is without a bound: messages wait for the plugin,
    /// and of the others there may be so many in a second.
    pub fn take(&self, frame: Option<FromClient>) -> Result<Asked, PageEndReason> {
        let broken = |_| PageEndReason::Broken;
        let in_time = |pace: &Pace| {
            let is_in_time = pace.turn(1) <= Instant::now();
            is_in_time.then_some(()).ok_or(PageEndReason::Broken)
        };
        match frame {
            // One of a client that is newer than this server.
            None => in_time(&self.frames)?,
            Some(FromClient::Open(_)) => return Err(PageEndReason::Broken),
            Some(FromClient::Message(data)) => {
                let mut state = self.state();
                if state.end.is_some() {
                    return Ok(Asked::Nothing);
                }
                let data = state.untaken.keep(&data).map_err(broken)?;
                drop(state);
                let held = self.share.take(cost(data.len()));
                let held = held.ok_or(PageEndReason::TooSlow)?;
                let mut state = self.state();
                if state.end.is_none() {
                    state.hold(Some(held));
                    state.from_client.push_back(data);
                    self.to_plugin.notify_one();
                }
            }
            Some(FromClient::Taken(taken)) => {
                in_time(&self.frames)?;
                let mut state = self.state();
                let before = state.under_way.len();
                state.under_way.take(taken).map_err(broken)?;
                let taken = before - state.under_way.len();
                state.give_back(taken);
                self.to_client.notify_one();
            }
            Some(FromClient::Picture(name)) => {
                in_time(&self.asks)?;
                check_picture_name(&name).map_err(broken)?;
                self.state().want(name.clone());
                return Ok(Asked::Picture(name));
            }
        }
        Ok(Asked::Nothing)
    }

    /// The client sends nothing more. What it sent before is still for the
    /// plugin.
    pub fn is_silent(&self) {
        self.state().is_silent = true;
        self.to_plugin.notify_one();
    }

    /// Waits for a message for the plugin, and says what the first one counts.
    /// It stays here until it is handed over. None when there will be no more.
    pub async fn next_for_plugin(&self) -> Option<usize> {
        loop {
            {
                let state = self.state();
                if let Some(data) = state.from_client.front() {
                    return Some(cost(data.len()));
                }
                if state.is_silent {
                    return None;
                }
            }
            self.to_plugin.notified().await;
        }
    }

    /// Hands over the first message for the plugin, if it is still there. The
    /// page can no longer give it up.
    pub fn hand_over(&self) -> Option<FromPage> {
        let mut state = self.state();
        let data = state.from_client.pop_front()?;
        let held = state.held.as_mut();
        let held = held.map(|held| held.part_with(cost(data.len())));
        Some(FromPage { data, held })
    }

    // ------------------------------------------------------------------
    // To the client
    // ------------------------------------------------------------------

    /// What there is to do about the client now, with `all` for the pace of the
    /// pictures of all pages.
    fn next(&self, all: &Pace) -> Next {
        let paces = Paces {
            messages: &self.messages,
            pictures: &self.pictures,
            all,
        };
        loop {
            let next = self.state().next(Instant::now(), &paces);
            let cost = match next {
                Ok(next) => return next,
                Err(NoRoom(cost)) => cost,
            };
            let Some(held) = self.share.take(cost) else {
                self.end(PageEndReason::TooSlow);
                return Next::Wait(None);
            };
            let mut state = self.state();
            if state.end.is_none() {
                state.part_held = Some(held);
            }
        }
    }

    /// Until when the client may take what is written to it now: what waits
    /// behind it waits, too.
    pub fn write_by(&self) -> Instant {
        let late_at = Instant::now() + MAX_PAGE_DELAY;
        let behind = self.state().late_at();
        behind.map_or(late_at, |behind| behind.min(late_at))
    }

    /// What goes to the client next. What the plugin says waits for the pace of
    /// the page, and the parts of pictures for theirs and for `all`.
    pub async fn next_for_client(&self, all: &Pace) -> ToClient {
        loop {
            match self.next(all) {
                Next::Send(frame) => return frame,
                Next::Wait(None) => self.to_client.notified().await,
                Next::Wait(Some(at)) => {
                    // Too late is an error either way.
                    let _ = tokio::time::timeout_at(at, self.to_client.notified()).await;
                }
            }
            if self.state().is_too_slow(Instant::now()) {
                self.end(PageEndReason::TooSlow);
            }
        }
    }
}

#[cfg(test)]
mod tests;
