//! What lies between a page and its client: what waits for the page, and what
//! it said and the client has not taken. Neither side waits for the other, and
//! neither makes it grow beyond its bounds.

use std::collections::VecDeque;
use std::mem::take;
use std::sync::Arc;

use parties_plugin_api::limits::{MAX_PAGE_MEMBERS, PAGE_SOUNDS_A_SECOND};
use parties_plugin_api::page::{Action, Difference, Page, PageFault, Size, is_packed_sound};
use parties_proto::limits::{MAX_PAGE_MESSAGES, PAGE_WINDOW};
use parties_proto::plugins::page::{PageError, Took, UnderWay, Untaken, cost};
use parties_proto::v2::PageCredit;

use super::open::PageEnd;
use crate::limits::MAX_PAGE_ACTIONS;

/// A member and the name the party shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The number the protocol uses.
    pub id: u64,
    /// The nickname, or the display name without one.
    pub name: String,
}

/// Where a page is and for whom.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    /// The user.
    pub me: Member,
    /// The place the page has, in logical pixels.
    pub place: Size,
    /// Fingers rather than a pointer.
    pub touch: bool,
    /// On a dark background.
    pub dark: bool,
    /// The user asked for less motion.
    pub still: bool,
    /// The user can see the page now.
    pub seen: bool,
    /// A tag of BCP 47.
    pub language: String,
}

/// What a page is told.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Input {
    Context(Context),
    Message(Vec<u8>),
    Members(Vec<Member>),
    Tick,
    Room,
    Action(Action),
}

/// What a page said since it was last asked. Something of it is there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// What differs on the page from the one that was taken before.
    pub page: Option<Difference>,
    /// For the server part, in this order.
    pub messages: Vec<Vec<u8>>,
    /// Sounds of the package to play now, by their paths below `assets/`.
    pub sounds: Vec<String>,
    /// It also asked for what cannot be the name of a sound. That alone is no
    /// news, and comes with the next there is.
    pub no_sound: bool,
    /// What to tell the server that the page took, if it is enough to tell.
    pub taken: Option<u32>,
    /// The newest page that broke a rule, which nobody sees. The one before it
    /// stays.
    pub fault: Option<PageFault>,
}

/// See the module.
#[derive(Debug, Default)]
pub(super) struct Desk {
    inputs: VecDeque<Input>,
    /// How many of them a person made.
    actions: usize,
    /// What waits of the server part, as the wire counts it.
    waiting: UnderWay,
    took: Took,
    /// What the page sent and the server part has not taken.
    untaken: Untaken,
    /// The longest message there was no room for since the page was told that
    /// there is.
    refused: Option<usize>,
    /// The newest page, if the client does not have it.
    newest: Option<Arc<Page>>,
    /// The one the client took last, on which a person acts.
    shown: Arc<Page>,
    /// All but the page and [`News::no_sound`].
    said: News,
    /// It asked for what cannot be the name of a sound.
    no_sound: bool,
    /// The newest context says that the page is seen, heard or not.
    is_seen: bool,
    /// So does the one the page heard last.
    knows_it_is_seen: bool,
    /// Nobody holds the page any more.
    pub(super) closed: bool,
    /// How it ended, once nothing of it is left.
    pub(super) end: Option<PageEnd>,
}

impl Desk {
    /// One for a page that begins with this.
    pub(super) fn new(context: Context) -> Self {
        let is_seen = context.seen;
        let inputs = VecDeque::from([Input::Context(context)]);
        Self {
            inputs,
            is_seen,
            knows_it_is_seen: is_seen,
            ..Self::default()
        }
    }

    // The client's side.

    /// Only the newest counts.
    pub(super) fn context(&mut self, context: Context) {
        self.is_seen = context.seen;
        self.replace(Input::Context(context));
    }

    /// Only the newest counts.
    pub(super) fn members(&mut self, mut members: Vec<Member>) {
        members.truncate(MAX_PAGE_MEMBERS);
        self.replace(Input::Members(members));
    }

    /// Takes the place of what waits of its kind, of which there is one at most.
    fn replace(&mut self, input: Input) {
        let kind = std::mem::discriminant(&input);
        let mut inputs = self.inputs.iter_mut();
        match inputs.find(|waiting| std::mem::discriminant(*waiting) == kind) {
            Some(waiting) => *waiting = input,
            None => self.inputs.push_back(input),
        }
    }

    pub(super) fn message(&mut self, data: &[u8]) -> Result<(), PageError> {
        // The length is looked at where it is taken as well.
        Took::default().message(data.len())?;
        let cost = cost(data.len());
        if !self.waiting.has_room(cost, PAGE_WINDOW) {
            return Err(PageError::NoRoom);
        }
        self.waiting.send(cost);
        // A copy: what arrives is a piece of what was read, and would keep all
        // of that.
        self.inputs.push_back(Input::Message(data.to_vec()));
        Ok(())
    }

    /// Whether it waits for the page now.
    pub(super) fn action(&mut self, action: Action) -> bool {
        if !self.shown.takes(&action) {
            return false;
        }
        if let Some(Input::Action(last)) = self.inputs.back_mut()
            && action.replaces(last)
        {
            *last = action;
            return true;
        }
        if self.actions >= MAX_PAGE_ACTIONS {
            return false;
        }
        self.actions += 1;
        self.inputs.push_back(Input::Action(action));
        true
    }

    /// The server part took what the page sent.
    pub(super) fn taken(&mut self, credit: PageCredit) -> Result<(), PageError> {
        self.untaken.take(credit)?;
        if self.refused.is_some_and(|len| self.untaken.has_room(len)) {
            self.refused = None;
            // Once is enough: one that has not heard yet is not told again.
            self.replace(Input::Room);
        }
        Ok(())
    }

    /// Everything the page said, and its newest page if there is one.
    pub(super) fn news(&mut self) -> (News, Option<Arc<Page>>) {
        if let Some(newest) = &self.newest {
            self.shown = Arc::clone(newest);
        }
        let (mut said, newest) = (take(&mut self.said), self.newest.take());
        if newest.is_some() || said != News::default() {
            said.no_sound = take(&mut self.no_sound);
        }
        (said, newest)
    }

    // The page's side.

    /// Whether there is anything for the client.
    pub(super) fn has_news(&self) -> bool {
        self.newest.is_some() || self.end.is_some() || self.said != News::default()
    }

    /// What the page hears next.
    pub(super) fn next(&mut self) -> Option<Input> {
        let input = self.inputs.pop_front()?;
        match &input {
            Input::Action(_) => self.actions -= 1,
            Input::Message(data) => self.took(data.len()),
            Input::Context(context) => self.knows_it_is_seen = context.seen,
            _ => {}
        }
        Some(input)
    }

    fn took(&mut self, len: usize) {
        let taken = |cost| u32::try_from(cost).ok();
        // Both were counted when it came in, by the same rules.
        let _ = taken(cost(len)).map(|cost| self.waiting.take(cost));
        if let Ok(Some(more)) = self.took.message(len) {
            let before = self.said.taken.unwrap_or(0);
            self.said.taken = Some(before.saturating_add(more));
        }
    }

    /// Whether a message is on its way. Nothing is copied before that is
    /// clear: `data` lies with the page. `may_send` is asked last, for it
    /// counts.
    pub(super) fn send(&mut self, data: &[u8], may_send: impl FnOnce() -> bool) -> bool {
        if !self.untaken.has_room(data.len()) {
            // One that is too long never has any.
            if Untaken::default().has_room(data.len()) {
                self.refused = self.refused.max(Some(data.len()));
            }
            return false;
        }
        // A server that says it took more than it was sent makes no more wait
        // here.
        if self.said.messages.len() >= MAX_PAGE_MESSAGES || !may_send() {
            return false;
        }
        let is_counted = self.untaken.send(data.len()).is_ok();
        if is_counted {
            self.said.messages.push(data.to_vec());
        }
        is_counted
    }

    /// Whether the page can have a sound now. `may_cue` hears whether the page
    /// is seen, and is asked last, for it counts. A page decides itself when it
    /// hears that nobody sees it any more, so that holds before it does. That
    /// somebody sees it again holds once it knows, as its sounds go by that.
    pub(super) fn may_cue(&self, may_cue: impl FnOnce(bool) -> bool) -> bool {
        self.said.sounds.len() < PAGE_SOUNDS_A_SECOND
            && may_cue(self.is_seen && self.knows_it_is_seen)
    }

    /// Whether this is on its way to the client, for a page that
    /// [may](Self::may_cue) have one. Of a name that cannot be one of a sound
    /// only that is remembered.
    pub(super) fn cue(&mut self, name: &str) -> bool {
        let is_sound = is_packed_sound(name);
        if is_sound {
            self.said.sounds.push(name.to_owned());
        } else {
            self.no_sound = true;
        }
        is_sound
    }

    /// A page takes the place of one that nobody took yet.
    pub(super) fn publish(&mut self, page: Page) {
        self.newest = Some(Arc::new(page));
    }

    pub(super) fn fault(&mut self, fault: PageFault) {
        self.said.fault = Some(fault);
    }
}

#[cfg(test)]
pub(super) mod tests;
