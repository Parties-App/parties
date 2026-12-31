//! What waits at a page, and what of it goes next.

use std::collections::VecDeque;

use parties_proto::bytes::Bytes;
use parties_proto::limits::{
    MAX_PAGE_PICTURES, PAGE_PICTURE_PART_LEN, PAGE_PICTURE_WINDOW, PAGE_WINDOW,
};
use parties_proto::plugins::page::{UnderWay, Untaken, cost};
use parties_proto::v2::page_server_frame::Kind as ToClient;
use parties_proto::v2::{PageCredit, PageEndReason, PagePicture};
use tokio::time::Instant;

use crate::net::pace::Pace;
use crate::net::plugins::pages::MAX_PAGE_DELAY;
use crate::net::plugins::pages::budget::Held;

#[derive(Debug, Default)]
pub(super) struct State {
    pub end: Option<PageEndReason>,
    /// What everything here counts together, and what is under way.
    pub held: Option<Held>,
    /// The messages for the plugin.
    pub from_client: VecDeque<Vec<u8>>,
    /// The client sends nothing more.
    pub is_silent: bool,
    pub untaken: Untaken,
    /// What the plugin took and the client does not know yet.
    pub credit: PageCredit,
    /// The messages of the plugin, each with the time since which it waits.
    pub messages: VecDeque<(Bytes, Instant)>,
    /// What they count together.
    pub waiting: usize,
    /// When the first of them may go.
    pub message_at: Option<Instant>,
    pub under_way: UnderWay,
    /// The names the client asked for, the one asked for last at the end.
    pub wanted: VecDeque<String>,
    /// What is to be told of them.
    pub due: VecDeque<(String, Option<Bytes>)>,
    pub sending: Option<Sending>,
    /// When the next part of a picture may go.
    pub part_at: Option<Instant>,
    /// The room for it.
    pub part_held: Option<Held>,
}

/// The picture on its way.
#[derive(Debug)]
pub(super) struct Sending {
    name: String,
    picture: Bytes,
    /// How much of it went.
    sent: usize,
}

/// What to do about the client.
#[derive(Debug, PartialEq)]
pub(super) enum Next {
    Send(ToClient),
    /// Nothing before something happens, or this time comes.
    Wait(Option<Instant>),
}

/// This much has to be taken from the budget first.
pub(super) struct NoRoom(pub usize);

/// How fast the client gets what is for it.
pub(super) struct Paces<'a> {
    pub messages: &'a Pace,
    pub pictures: &'a Pace,
    /// That of the pictures of all pages.
    pub all: &'a Pace,
}

impl State {
    pub fn hold(&mut self, more: Option<Held>) {
        match (&mut self.held, more) {
            (Some(held), Some(more)) => held.absorb(more),
            (held @ None, more) => *held = more,
            (Some(_), None) => {}
        }
    }

    pub fn give_back(&mut self, len: usize) {
        if let Some(held) = &mut self.held {
            held.give_back(len);
        }
    }

    /// A message waits for longer than it may.
    pub fn is_too_slow(&self, now: Instant) -> bool {
        self.late_at().is_some_and(|at| at <= now)
    }

    pub fn late_at(&self) -> Option<Instant> {
        let (_, since) = self.messages.front()?;
        Some(*since + MAX_PAGE_DELAY)
    }

    /// Notes that the client asked for this one.
    pub fn want(&mut self, name: String) {
        self.wanted.retain(|wanted| *wanted != name);
        if self.wanted.len() >= MAX_PAGE_PICTURES
            && let Some(forgotten) = self.wanted.pop_front()
        {
            self.give_up(&forgotten);
        }
        self.wanted.push_back(name);
    }

    /// This is the picture with that name from now on. One that was on its way
    /// is given up.
    pub fn picture(&mut self, name: String, picture: Option<Bytes>) {
        if !self.wanted.contains(&name) {
            return;
        }
        self.give_up(&name);
        self.due.push_back((name, picture));
    }

    /// Nothing more of this picture goes to the client, whether it waits or is
    /// on its way.
    fn give_up(&mut self, name: &str) {
        self.sending.take_if(|sending| sending.name == name);
        self.due.retain(|(due, _)| due != name);
    }

    /// Credit goes first, for a client may wait for it, and messages before the
    /// next part of a picture. While a message waits for its pace a part may
    /// go, but not while it waits for the client.
    pub fn next(&mut self, now: Instant, paces: &Paces<'_>) -> Result<Next, NoRoom> {
        if self.credit.messages > 0 {
            let credit = core::mem::take(&mut self.credit);
            return Ok(Next::Send(ToClient::Taken(credit)));
        }
        let mut wait = self.late_at();
        if let Some((first, _)) = self.messages.front() {
            let cost = cost(first.len());
            if !self.under_way.has_room(cost, PAGE_WINDOW) {
                return Ok(Next::Wait(wait));
            }
            let turn = || paces.messages.turn(cost);
            let at = *self.message_at.get_or_insert_with(turn);
            if at <= now
                && let Some(data) = self.next_message()
            {
                return Ok(Next::Send(ToClient::Message(data)));
            }
            wait = earlier(wait, Some(at));
        }
        Ok(match self.next_part(now, paces)? {
            Next::Wait(part) => Next::Wait(earlier(wait, part)),
            part => part,
        })
    }

    /// The next message, if there is room for it on the way.
    pub fn next_message(&mut self) -> Option<Bytes> {
        let (first, _) = self.messages.front()?;
        let cost = cost(first.len());
        if !self.under_way.has_room(cost, PAGE_WINDOW) {
            return None;
        }
        self.message_at = None;
        self.waiting = self.waiting.saturating_sub(cost);
        self.under_way.send(cost);
        self.messages.pop_front().map(|(data, _)| data)
    }

    fn next_part(&mut self, now: Instant, paces: &Paces<'_>) -> Result<Next, NoRoom> {
        let Some(cost) = self.next_part_len().map(cost) else {
            return Ok(Next::Wait(None));
        };
        if !self.under_way.has_room(cost, PAGE_PICTURE_WINDOW) {
            return Ok(Next::Wait(None));
        }
        let turn = || paces.pictures.turn(cost).max(paces.all.turn(cost));
        let at = *self.part_at.get_or_insert_with(turn);
        if at > now {
            return Ok(Next::Wait(Some(at)));
        }
        // Another picture than the one it was taken for has other parts.
        self.part_held.take_if(|held| held.len() != cost);
        let Some(held) = self.part_held.take() else {
            return Err(NoRoom(cost));
        };
        let Some(part) = self.part() else {
            return Ok(Next::Wait(None));
        };
        self.part_at = None;
        self.hold(Some(held));
        self.under_way.send(cost);
        Ok(Next::Send(ToClient::Picture(part)))
    }

    fn next_part_len(&self) -> Option<usize> {
        let left = match &self.sending {
            Some(sending) => sending.picture.len() - sending.sent,
            None => {
                let (_, picture) = self.due.front()?;
                picture.as_ref().map_or(0, Bytes::len)
            }
        };
        Some(left.min(PAGE_PICTURE_PART_LEN))
    }

    fn part(&mut self) -> Option<PagePicture> {
        let mut part = PagePicture::default();
        let mut sending = match self.sending.take() {
            Some(sending) => sending,
            None => {
                let (name, picture) = self.due.pop_front()?;
                let picture = picture.unwrap_or_default();
                part.name.clone_from(&name);
                part.len = u32::try_from(picture.len()).ok()?;
                let sent = 0;
                Sending {
                    name,
                    picture,
                    sent,
                }
            }
        };
        let end = sending.picture.len();
        let end = end.min(sending.sent + PAGE_PICTURE_PART_LEN);
        part.data = sending.picture.slice(sending.sent..end);
        sending.sent = end;
        if end < sending.picture.len() {
            self.sending = Some(sending);
        }
        Some(part)
    }
}

fn earlier(one: Option<Instant>, other: Option<Instant>) -> Option<Instant> {
    one.into_iter().chain(other).min()
}
