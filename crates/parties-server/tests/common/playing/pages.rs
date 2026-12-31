//! The open pages as the test has them, without a network: what the plugin and
//! the client of each were told, and whether that is what may be.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use parties_perm::{ChannelId, Permissions, UserId};
use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::v2::{OpenPage, PageEndReason};
use parties_server::ids::ActivityId;
use parties_server::model::ChannelKind;
use parties_server::plugins::{PageEar, PageNews, RunId};

use super::super::{Client, Harness, viewable};
use super::Told;

/// A page somebody opened.
#[derive(Clone, Debug)]
pub struct HeldPage {
    pub session: SessionId,
    user: UserId,
    activity: u64,
    plugin: PluginId,
    run: RunId,
    /// The number the plugin has for it.
    pub view: u64,
    /// The client closed it.
    is_closed: bool,
    /// What its client was told of its end.
    ends: Arc<Mutex<Vec<PageEndReason>>>,
}

impl HeldPage {
    /// Why it is over, if it is. It is told once.
    pub fn end(&self) -> Option<PageEndReason> {
        let ends = self.ends.lock().expect("the ends");
        assert!(ends.len() <= 1, "it ends once: {ends:?}");
        ends.first().copied()
    }

    fn is_open(&self) -> bool {
        !self.is_closed && self.end().is_none()
    }
}

impl Told {
    pub(super) fn page_opened(&mut self, view: u64, activity: u64) {
        assert!(self.activities.contains_key(&activity), "it knows of what");
        let before = self.pages.insert(view, activity);
        assert_eq!(before, None, "it is told of a page once");
    }

    pub(super) fn page_closed(&mut self, view: u64) {
        let before = self.pages.remove(&view);
        assert!(before.is_some(), "it hears of the end once, and of its own");
    }
}

impl Harness {
    /// Asks for a page of an activity.
    pub fn open_page(&mut self, by: Client, activity: u64) -> Result<HeldPage, PageEndReason> {
        let ends = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&ends);
        let ear = PageEar::new(move |news| {
            if let PageNews::Ended(reason) = news {
                told.lock().expect("the ends").push(reason);
            }
        });
        let open = OpenPage {
            activity_id: activity,
            language: "en".to_owned(),
        };
        let (opened, outcome) = self.world.open_page(by.session, &open, |_| ear, self.now);
        self.absorb(outcome);
        let opened = opened?;
        assert_eq!(opened.user, by.user);
        let plugin = self.durable().activities[&ActivityId(activity)]
            .plugin
            .clone();
        let page = HeldPage {
            session: by.session,
            user: by.user,
            activity,
            run: self.plugin_run(plugin.as_str()),
            plugin,
            view: opened.view,
            is_closed: false,
            ends,
        };
        self.plugins.pages.push(page.clone());
        Ok(page)
    }

    /// Whoever served a page says that it is done with it.
    pub fn close_page(&mut self, page: &HeldPage) {
        let outcome = self.world.page_closed(page.session, page.view, self.now);
        self.absorb(outcome);
        for held in &mut self.plugins.pages {
            held.is_closed |= held.view == page.view && held.session == page.session;
        }
    }

    /// The pages nobody closed and nothing ended.
    pub fn open_pages(&self) -> Vec<HeldPage> {
        let pages = self.plugins.pages.iter();
        pages.filter(|page| page.is_open()).cloned().collect()
    }

    /// Every open page is of somebody who is there and may have it, and of a
    /// run that goes on and knows it. A run knows of no others.
    pub(super) fn check_pages(&self) {
        let d = self.durable();
        let mut open: BTreeMap<&PluginId, BTreeSet<u64>> = BTreeMap::new();
        for page in self.plugins.pages.iter().filter(|page| page.is_open()) {
            assert!(self.mirrors.contains_key(&page.session), "{page:?}");
            let activity = d.activities.get(&ActivityId(page.activity));
            let channel = activity.unwrap_or_else(|| panic!("{page:?}")).channel;
            assert!(self.may_have_page(page.user, channel), "{page:?}");
            let playing = self.plugins.playing.get(&page.plugin);
            let run = playing.map(|playing| playing.run);
            assert_eq!(run, Some(page.run), "{page:?}");
            open.entry(&page.plugin).or_default().insert(page.view);
        }
        for (id, playing) in &self.plugins.playing {
            let known: BTreeSet<u64> = playing.told().pages.keys().copied().collect();
            assert_eq!(known, open.remove(id).unwrap_or_default(), "{id}");
        }
    }

    /// Whether somebody has to get a page of an activity that is there.
    pub fn may_open_page(&self, by: Client, activity: u64) -> bool {
        let activity = &self.durable().activities[&ActivityId(activity)];
        let runs = self.plugins.playing.contains_key(&activity.plugin);
        runs && self.may_have_page(by.user, activity.channel)
    }

    fn may_have_page(&self, user: UserId, channel: ChannelId) -> bool {
        let d = self.durable();
        let seen = viewable(d, user, self.now);
        let mut needed = Permissions::VIEW_CHANNEL | Permissions::USE_ACTIVITIES;
        if d.channels[&channel].kind == ChannelKind::Voice {
            needed |= Permissions::CONNECT;
        }
        seen.get(&channel).is_some_and(|held| held.contains(needed))
    }
}
