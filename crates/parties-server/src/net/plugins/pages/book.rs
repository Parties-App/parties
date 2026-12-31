//! Which pages a run of a plugin has, and the pictures of its activities. What
//! a plugin says to a page goes through here, and not through the world.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use parties_plugin_host::Credit;
use parties_plugin_host::world::{ActivityId, View, ViewId};
use parties_proto::bytes::Bytes;
use parties_proto::plugins::page::cost;
use tokio::time::Instant;

use super::{PLUGIN_LEN_A_SECOND, PLUGIN_LEN_AT_ONCE};
use crate::net::pace::Pace;
use crate::plugins::{PageEar, PageNews};

/// The pages of one run.
#[derive(Debug)]
pub(in crate::net::plugins) struct Book {
    pages: Mutex<Pages>,
    /// How fast the plugin speaks to all of them together.
    pace: Pace,
}

#[derive(Debug, Default)]
struct Pages {
    activities: BTreeMap<ActivityId, Pictures>,
    open: BTreeMap<ViewId, Open>,
}

/// The pictures of an activity by their names. The host has counted them.
type Pictures = BTreeMap<String, Bytes>;

#[derive(Clone, Debug)]
struct Open {
    activity: ActivityId,
    ear: PageEar,
}

impl Book {
    pub fn new() -> Self {
        Self {
            pages: Mutex::default(),
            pace: Pace::of_bytes(PLUGIN_LEN_A_SECOND, PLUGIN_LEN_AT_ONCE),
        }
    }

    /// A page is told while this is held, so that it hears everything in the
    /// order in which it happened. It never asks back.
    fn pages(&self) -> MutexGuard<'_, Pages> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An activity that begins may have pictures and pages.
    pub fn begin(&self, activity: ActivityId) {
        self.pages().activities.entry(activity).or_default();
    }

    /// It is over: its pictures go, and no page of it is told anything more.
    pub fn end(&self, activity: ActivityId) {
        let mut pages = self.pages();
        pages.activities.remove(&activity);
        pages.open.retain(|_, open| open.activity != activity);
    }

    pub fn open(&self, view: &View, ear: PageEar) {
        let activity = view.activity;
        self.pages().open.insert(view.id, Open { activity, ear });
    }

    pub fn close(&self, view: ViewId) {
        self.pages().open.remove(&view);
    }

    /// When the plugin may say something of this length to these pages, as far
    /// as they are open. How fast each of them gets it is up to the page, or one
    /// that is told much would hold up the others.
    pub fn turn(&self, views: &[ViewId], len: usize) -> Instant {
        let pages = self.pages();
        let is_open = |view: &&ViewId| pages.open.contains_key(view);
        let open = views.iter().filter(is_open).count();
        self.pace.turn(cost(len).saturating_mul(open))
    }

    /// The plugin says something to these pages.
    pub fn send(&self, views: &[ViewId], data: &Bytes) {
        let pages = self.pages();
        for view in views {
            pages.tell(*view, PageNews::Message(data.clone()));
        }
    }

    /// The plugin took a message of a page.
    pub fn taken(&self, credit: Credit) {
        let news = PageNews::Taken(credit.bytes);
        self.pages().tell(credit.view, news);
    }

    /// A picture is another one, or gone. One of an activity that is over is
    /// left out: the plugin gave it before it could hear of the end.
    pub fn set_picture(&self, activity: ActivityId, name: &str, picture: Option<Bytes>) {
        let mut pages = self.pages();
        let Some(pictures) = pages.activities.get_mut(&activity) else {
            return;
        };
        match &picture {
            Some(picture) => pictures.insert(name.to_owned(), picture.clone()),
            None => pictures.remove(name),
        };
        let open = pages.open.values();
        for open in open.filter(|open| open.activity == activity) {
            let news = PageNews::Picture(name.to_owned(), picture.clone());
            open.ear.hear(news);
        }
    }

    /// Tells a page what the picture with this name is.
    pub fn picture(&self, view: ViewId, name: String) {
        let pages = self.pages();
        let open = pages.open.get(&view);
        let pictures = open.and_then(|open| pages.activities.get(&open.activity));
        let picture = pictures.and_then(|pictures| pictures.get(&name).cloned());
        pages.tell(view, PageNews::Picture(name, picture));
    }
}

impl Pages {
    fn tell(&self, view: ViewId, news: PageNews) {
        if let Some(open) = self.open.get(&view) {
            open.ear.hear(news);
        }
    }
}

#[cfg(test)]
mod tests;
