//! What waits for a plugin (docs/architecture/21-plugins.md, section 4.1).
//!
//! The messages of every page have a queue of their own and are taken by
//! turns, one after each other event. All other events have one queue
//! together. It takes the time as an argument.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use crate::limits::{MAX_EVENTS, MAX_MESSAGE_LEN, MAX_PAGE_LEN, MAX_PAGE_MESSAGES, MAX_VIEWS};
use crate::world::{
    Activity, ActivityId, ChatMessage, Command, Event, MemberId, Presence, SoundEnd, View, ViewId,
    ViewMessage,
};

/// The plugin has as much to do as may wait for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the plugin is busy")]
pub struct Busy;

/// Why a message of a page is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    /// The page is not open.
    #[error("the page is not open")]
    Closed,
    /// The message is too long.
    #[error("a message has {MAX_MESSAGE_LEN} bytes at most")]
    TooLong,
    /// More waits already than its client was allowed to send. It is no
    /// client of ours, and the page is to be closed.
    #[error("the page sent more than there was room for")]
    Full,
}

/// What the client of a page may send again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credit {
    /// The page.
    pub view: ViewId,
    /// Bytes of the message the plugin took.
    pub bytes: usize,
}

/// One open page, or one the plugin was not told the end of yet.
#[derive(Debug, Default)]
struct Page {
    messages: VecDeque<ViewMessage>,
    bytes: usize,
    /// The plugin knows of it.
    told: bool,
    closed: bool,
}

/// Coming and going that found no room. The last state is kept.
#[derive(Debug)]
struct Late {
    key: Key,
    event: Event,
}

/// Who came or went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Member(ActivityId, MemberId),
    View(ViewId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    No,
    Asked,
    Told,
}

/// Everything that waits for one run of a plugin.
#[derive(Debug)]
pub(crate) struct Queues {
    events: VecDeque<Event>,
    /// Those of `events` that count to [`MAX_EVENTS`].
    ordinary: usize,
    late: VecDeque<Late>,
    pages: BTreeMap<ViewId, Page>,
    /// The pages that have messages for the plugin, whose turn it is first.
    turns: VecDeque<ViewId>,
    pages_next: bool,
    begun: bool,
    stop: Stop,
    waiting_since: Option<Instant>,
    chat_left_out: u64,
}

impl Queues {
    /// Those of a new run. `there` are the activities that run already.
    pub(crate) fn new(there: Vec<Activity>, now: Instant) -> Self {
        let there = there.into_iter().map(Event::ActivityStarted);
        Self {
            events: std::iter::once(Event::Configured).chain(there).collect(),
            ordinary: 0,
            late: VecDeque::new(),
            pages: BTreeMap::new(),
            turns: VecDeque::new(),
            pages_next: false,
            begun: false,
            stop: Stop::No,
            waiting_since: Some(now),
            chat_left_out: 0,
        }
    }

    /// The settings were changed. Once is enough for all changes the plugin
    /// has not looked at.
    pub(crate) fn configured(&mut self, now: Instant) {
        let waits = |event: &Event| matches!(event, Event::Configured);
        if !self.events.iter().any(waits) {
            self.vital(Event::Configured, now);
        }
    }

    pub(crate) fn activity_started(&mut self, activity: Activity, now: Instant) {
        self.vital(Event::ActivityStarted(activity), now);
    }

    /// The activity is over, and with it whatever the plugin was to hear of
    /// it. Its pages were closed before.
    pub(crate) fn activity_ended(&mut self, id: ActivityId, now: Instant) {
        let started = |event: &Event| matches!(event, Event::ActivityStarted(new) if new.id == id);
        if self.events.iter().any(started) {
            self.forget(id);
            return;
        }
        for late in std::mem::take(&mut self.late) {
            match late.key {
                Key::Member(activity, _) if activity == id => {}
                // The ends of its pages come before its own.
                Key::View(_) => self.ordinary(late.event),
                Key::Member(..) => self.late.push_back(late),
            }
        }
        self.vital(Event::ActivityEnded(id), now);
    }

    /// A sound of the plugin is over.
    pub(crate) fn sound_ended(&mut self, end: SoundEnd, now: Instant) {
        self.vital(Event::SoundEnded(end), now);
    }

    /// How many ends of sounds wait.
    pub(crate) fn sound_ends(&self) -> usize {
        let is_end = |event: &&Event| matches!(event, Event::SoundEnded(_));
        self.events.iter().filter(is_end).count()
    }

    /// The plugin never hears of this activity.
    fn forget(&mut self, id: ActivityId) {
        self.late
            .retain(|late| !matches!(late.key, Key::Member(activity, _) if activity == id));
        let mut unknown = Vec::new();
        for event in std::mem::take(&mut self.events) {
            let ordinary = is_ordinary(&event);
            let belongs = match &event {
                Event::ActivityStarted(activity) => activity.id == id,
                Event::ViewOpened(view) if view.activity == id => {
                    unknown.push(view.id);
                    true
                }
                Event::ViewClosed(view) => unknown.contains(view),
                Event::VoiceJoined(presence) | Event::VoiceLeft(presence) => {
                    presence.activity == id
                }
                _ => false,
            };
            if !belongs {
                self.events.push_back(event);
            } else if ordinary {
                self.ordinary -= 1;
            }
        }
        for view in unknown {
            self.pages.remove(&view);
            self.late.retain(|late| late.key != Key::View(view));
        }
        self.refill();
    }

    pub(crate) fn view_opened(&mut self, view: View, now: Instant) -> Result<(), Busy> {
        if self.is_full() || self.pages.len() >= MAX_VIEWS || self.pages.contains_key(&view.id) {
            return Err(Busy);
        }
        self.pages.insert(view.id, Page::default());
        self.ordinary(Event::ViewOpened(view));
        self.now_waits(now);
        Ok(())
    }

    pub(crate) fn view_closed(&mut self, id: ViewId, now: Instant) {
        let full = self.is_full();
        let Some(page) = self.pages.get_mut(&id).filter(|page| !page.closed) else {
            return;
        };
        page.closed = true;
        if !full {
            self.ordinary(Event::ViewClosed(id));
        } else if page.told {
            let (key, event) = (Key::View(id), Event::ViewClosed(id));
            self.late.push_back(Late { key, event });
        } else {
            // There is no room to tell of a page that came and went.
            self.pages.remove(&id);
            self.events
                .retain(|event| !matches!(event, Event::ViewOpened(view) if view.id == id));
            self.ordinary -= 1;
            self.refill();
        }
        self.now_waits(now);
    }

    pub(crate) fn message(&mut self, message: ViewMessage, now: Instant) -> Result<(), PageError> {
        let open = self.pages.get_mut(&message.view);
        let page = open.filter(|page| !page.closed).ok_or(PageError::Closed)?;
        let len = message.data.len();
        if len > MAX_MESSAGE_LEN {
            return Err(PageError::TooLong);
        }
        if page.messages.len() >= MAX_PAGE_MESSAGES || page.bytes + len > MAX_PAGE_LEN {
            return Err(PageError::Full);
        }
        page.bytes += len;
        if page.told && page.messages.is_empty() {
            self.turns.push_back(message.view);
        }
        page.messages.push_back(message);
        self.now_waits(now);
        Ok(())
    }

    pub(crate) fn voice_joined(&mut self, presence: Presence, now: Instant) {
        self.presence(&presence.clone(), Event::VoiceJoined(presence), now);
    }

    pub(crate) fn voice_left(&mut self, presence: Presence, now: Instant) {
        self.presence(&presence.clone(), Event::VoiceLeft(presence), now);
    }

    fn presence(&mut self, presence: &Presence, event: Event, now: Instant) {
        if self.is_full() {
            let key = Key::Member(presence.activity, presence.member.id);
            let known = self.late.iter().position(|late| late.key == key);
            // Whoever came and went is where the plugin believes them to be.
            let back = known.is_some_and(|index| {
                std::mem::discriminant(&self.late[index].event) != std::mem::discriminant(&event)
            });
            match known {
                Some(index) if back => drop(self.late.remove(index)),
                Some(index) => self.late[index].event = event,
                None => self.late.push_back(Late { key, event }),
            }
        } else {
            self.ordinary(event);
        }
        self.now_waits(now);
    }

    pub(crate) fn command(&mut self, command: Command, now: Instant) -> Result<(), Busy> {
        if self.is_full() {
            return Err(Busy);
        }
        self.ordinary(Event::Command(command));
        self.now_waits(now);
        Ok(())
    }

    /// A chat message the plugin has no time for is left out.
    pub(crate) fn chat_message(&mut self, message: ChatMessage, now: Instant) {
        if self.is_full() {
            self.chat_left_out += 1;
            return;
        }
        self.ordinary(Event::ChatMessage(message));
        self.now_waits(now);
    }

    /// How many chat messages were left out since this was asked last, once
    /// there is room again.
    pub(crate) fn chat_left_out(&mut self) -> Option<u64> {
        let count = self.chat_left_out;
        if count == 0 || self.is_full() {
            return None;
        }
        self.chat_left_out = 0;
        Some(count)
    }

    /// The plugin is to end. It hears of nothing else any more.
    pub(crate) fn stop(&mut self, now: Instant) {
        if self.stop == Stop::No {
            self.stop = Stop::Asked;
            self.now_waits(now);
        }
    }

    /// What the plugin gets next, with what the page may send for it.
    pub(crate) fn take(&mut self, now: Instant) -> Option<(Event, Option<Credit>)> {
        let taken = self.next()?;
        self.begun = true;
        self.waiting_since = self.waits().then_some(now);
        Some(taken)
    }

    /// The plugin was told to stop: nothing comes behind that.
    pub(crate) fn is_over(&self) -> bool {
        self.stop == Stop::Told
    }

    /// Something is there for the plugin.
    pub(crate) fn waits(&self) -> bool {
        match self.stop {
            Stop::No => !self.events.is_empty() || !self.turns.is_empty(),
            Stop::Asked => true,
            Stop::Told => false,
        }
    }

    /// When the plugin will have taken nothing for this long.
    pub(crate) fn hangs_at(&self, after: Duration) -> Option<Instant> {
        self.waiting_since.map(|since| since + after)
    }

    fn next(&mut self) -> Option<(Event, Option<Credit>)> {
        match self.stop {
            Stop::Asked if self.begun => {
                self.stop = Stop::Told;
                return Some((Event::Stopping, None));
            }
            Stop::Told => return None,
            _ => {}
        }
        if self.pages_next || self.events.is_empty() {
            self.pages_next = false;
            if let Some(view) = self.turns.pop_front() {
                return self.next_message(view);
            }
        }
        self.pages_next = true;
        // What a page sent comes before its end.
        if let Some(Event::ViewClosed(view)) = self.events.front() {
            let view = *view;
            if let Some(index) = self.turns.iter().position(|waiting| *waiting == view) {
                self.turns.remove(index);
                return self.next_message(view);
            }
        }
        let event = self.events.pop_front()?;
        if is_ordinary(&event) {
            self.ordinary -= 1;
        }
        match &event {
            Event::ViewOpened(view) => {
                if let Some(page) = self.pages.get_mut(&view.id) {
                    page.told = true;
                    if !page.messages.is_empty() {
                        self.turns.push_back(view.id);
                    }
                }
            }
            Event::ViewClosed(view) => drop(self.pages.remove(view)),
            _ => {}
        }
        self.refill();
        Some((event, None))
    }

    fn next_message(&mut self, view: ViewId) -> Option<(Event, Option<Credit>)> {
        let page = self.pages.get_mut(&view)?;
        let message = page.messages.pop_front()?;
        let bytes = message.data.len();
        page.bytes -= bytes;
        if !page.messages.is_empty() {
            self.turns.push_back(view);
        }
        let credit = (!page.closed).then_some(Credit { view, bytes });
        Some((Event::ViewMessage(message), credit))
    }

    /// Late events keep their place: while some wait, others wait behind.
    fn is_full(&self) -> bool {
        self.ordinary >= MAX_EVENTS || !self.late.is_empty()
    }

    fn refill(&mut self) {
        while self.ordinary < MAX_EVENTS {
            let Some(late) = self.late.pop_front() else {
                return;
            };
            self.ordinary(late.event);
        }
    }

    fn ordinary(&mut self, event: Event) {
        self.ordinary += 1;
        self.events.push_back(event);
    }

    fn vital(&mut self, event: Event, now: Instant) {
        self.events.push_back(event);
        self.now_waits(now);
    }

    fn now_waits(&mut self, now: Instant) {
        if self.waiting_since.is_none() && self.waits() {
            self.waiting_since = Some(now);
        }
    }
}

/// Whether an event counts to [`MAX_EVENTS`]. The others are few: there are 64
/// activities at a time, one that ends before the plugin heard of it is not
/// told of, and nobody plays while too many ends of sounds wait.
fn is_ordinary(event: &Event) -> bool {
    !matches!(
        event,
        Event::Configured
            | Event::ActivityStarted(_)
            | Event::ActivityEnded(_)
            | Event::SoundEnded(_)
            | Event::Stopping
    )
}

#[cfg(test)]
mod tests;
