//! What pages say until a plugin has it: how fast each member speaks, and how
//! much may lie at plugins that take nothing.
//!
//! No page can give that back once it is handed on. So it has bounds of its
//! own, and what is beyond them stays at its page, which can.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use parties_perm::UserId;
use parties_plugin_api::manifest::PluginId;
use parties_proto::bytes::Bytes;
use parties_proto::limits::{MAX_PAGE_LEN, PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::budget::Held;
use super::page::Page;
use crate::net::limits::MAX_PAGES_HELD;
use crate::net::pace::Pace;

/// How much a member has at plugins that did not take it, from all their pages
/// and connections, those that are closed included.
const MAX_MEMBER_UNTAKEN: usize = 4 * MAX_PAGE_LEN;

/// How much lies at one plugin, from whomever. One that hangs holds up what
/// other members say to it, and what a member who has all of theirs there says
/// to any plugin.
const MAX_PLUGIN_UNTAKEN: usize = 16 * 1024 * 1024;

/// How much lies at all plugins together. Several that hang hold up what is
/// said to the others until they are ended, and cost none of them a page.
const MAX_ALL_UNTAKEN: usize = 32 * 1024 * 1024;

const _: () = {
    assert!(MAX_ALL_UNTAKEN <= MAX_PAGES_HELD / 2);
    assert!(MAX_PLUGIN_UNTAKEN <= MAX_ALL_UNTAKEN / 2);
};

/// Whoever speaks to plugins, and the plugins that are spoken to.
#[derive(Debug)]
pub(super) struct Speakers {
    members: Mutex<BTreeMap<UserId, Arc<Speaker>>>,
    plugins: Mutex<BTreeMap<PluginId, Weak<Semaphore>>>,
    room: Arc<Semaphore>,
}

/// A member, over all their connections.
#[derive(Debug)]
struct Speaker {
    pace: Pace,
    room: Arc<Semaphore>,
}

/// The way from the pages of a member to a plugin.
#[derive(Debug)]
pub(super) struct Way {
    speaker: Arc<Speaker>,
    plugin: Arc<Semaphore>,
    all: Arc<Semaphore>,
}

/// A message that no plugin took yet. It counts until it is dropped, and its
/// member is not forgotten before.
struct Untaken {
    data: Vec<u8>,
    _held: Option<Held>,
    _rooms: [OwnedSemaphorePermit; 3],
    _speaker: Arc<Speaker>,
}

impl AsRef<[u8]> for Untaken {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl Speakers {
    pub fn new() -> Self {
        Self {
            members: Mutex::default(),
            plugins: Mutex::default(),
            room: Arc::new(Semaphore::new(MAX_ALL_UNTAKEN)),
        }
    }

    pub fn way(&self, user: UserId, plugin: &PluginId) -> Way {
        Way {
            speaker: self.speaker(user),
            plugin: self.room_at(plugin),
            all: Arc::clone(&self.room),
        }
    }

    /// Nobody gets anything anew by coming back: a member is forgotten when
    /// they have no page, no message at a plugin, and all of their burst again.
    fn speaker(&self, user: UserId) -> Arc<Speaker> {
        let mut members = self.members.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(speaker) = members.get(&user) {
            return Arc::clone(speaker);
        }
        members.retain(|_, speaker| Arc::strong_count(speaker) > 1 || !speaker.pace.is_rested());
        let speaker = Arc::new(Speaker {
            pace: Pace::of_turns(PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE),
            room: Arc::new(Semaphore::new(MAX_MEMBER_UNTAKEN)),
        });
        members.insert(user, Arc::clone(&speaker));
        speaker
    }

    /// The room at a plugin, whichever run of it: one that was ended may still
    /// have something.
    fn room_at(&self, plugin: &PluginId) -> Arc<Semaphore> {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(room) = plugins.get(plugin).and_then(Weak::upgrade) {
            return room;
        }
        plugins.retain(|_, room| room.strong_count() > 0);
        let room = Arc::new(Semaphore::new(MAX_PLUGIN_UNTAKEN));
        plugins.insert(plugin.clone(), Arc::downgrade(&room));
        room
    }
}

impl Way {
    /// The next message of the page, once its member may say it and there is
    /// room for it at the plugin. Until then it is the page that has it. None
    /// when there will be no more.
    pub async fn next(&self, page: &Page) -> Option<Bytes> {
        loop {
            let cost = page.next_for_plugin().await?;
            tokio::time::sleep_until(self.speaker.pace.turn(1)).await;
            let rooms = self.rooms(cost).await?;
            // It is gone if the page ended meanwhile.
            if let Some(message) = page.hand_over() {
                return Some(Bytes::from_owner(Untaken {
                    data: message.data,
                    _held: message.held,
                    _rooms: rooms,
                    _speaker: Arc::clone(&self.speaker),
                }));
            }
        }
    }

    /// Nobody closes any of these, so there is always an answer in the end.
    async fn rooms(&self, cost: usize) -> Option<[OwnedSemaphorePermit; 3]> {
        let cost = u32::try_from(cost).ok()?;
        let take = |room: &Arc<Semaphore>| Arc::clone(room).acquire_many_owned(cost);
        let member = take(&self.speaker.room).await.ok()?;
        let plugin = take(&self.plugin).await.ok()?;
        let all = take(&self.all).await.ok()?;
        Some([member, plugin, all])
    }
}

#[cfg(test)]
mod tests;
