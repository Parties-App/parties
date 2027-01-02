//! The open pages of the activities (`docs/architecture/21-plugins.md`
//! section 6): who may open one, and what ends it.
//!
//! The world knows of every page whose it is, and nothing of what goes over
//! it. A page belongs to a session, to an activity and to one run of the
//! plugin, and is over with any of them. The plugin hears of the end once, the
//! client is told why.

use std::collections::BTreeMap;

use parties_perm::activities::takes_part;
use parties_perm::{ChannelId, Permissions, Timestamp, UserId};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world as host;
use parties_proto::ids::SessionId;
use parties_proto::v2::{self, PageEndReason};

use super::super::{Scope, World};
use super::PluginDesk;
use crate::ids::ActivityId;
use crate::model::ChannelKind;
use crate::outcome::Outcome;
use crate::plugins::{Ear, News, PageEar, PageNews, RunId};

/// A page somebody has open.
#[derive(Debug)]
pub(super) struct Page {
    activity: ActivityId,
    plugin: PluginId,
    run: RunId,
    ear: PageEar,
}

/// The session that has a page, and the number the plugin has for it.
type PageKey = (SessionId, u64);

/// All open pages, those of a session beside each other.
pub(super) type OpenPages = BTreeMap<PageKey, Page>;

/// What whoever serves a page has to know of it.
#[derive(Clone, Debug)]
pub struct OpenedPage {
    /// The number the plugin knows it by.
    pub view: u64,
    /// Whose it is.
    pub user: UserId,
    /// Of which plugin it is.
    pub plugin: PluginId,
    /// The run it belongs to, which hears of what the page sends.
    pub ear: Ear,
}

impl World {
    /// A session opens a page. `ear` gets to know of which plugin it is, and
    /// what it gives hears of what that does for the page, and of its end.
    ///
    /// The outcome is one of the world; that there is no page is no failure of
    /// it. Whoever serves the page says when it is over
    /// ([`World::page_closed`]).
    pub fn open_page(
        &mut self,
        session: SessionId,
        open: &v2::OpenPage,
        ear: impl FnOnce(&PluginId) -> PageEar,
        now: Timestamp,
    ) -> (Result<OpenedPage, PageEndReason>, Outcome) {
        self.begin(now);
        let opened = self.begin_page(session, open, ear);
        (opened, self.finish())
    }

    fn begin_page(
        &mut self,
        session: SessionId,
        open: &v2::OpenPage,
        ear: impl FnOnce(&PluginId) -> PageEar,
    ) -> Result<OpenedPage, PageEndReason> {
        let id = ActivityId(open.activity_id);
        let user = self.session_user(session);
        let user = user.ok_or(PageEndReason::NotFound)?;
        let activity = self.d.activities.get(&id);
        let activity = activity.ok_or(PageEndReason::NotFound)?;
        let plugin = activity.plugin.clone();
        // One they do not see is one that is not there.
        match self.may_not_have_page(user, activity.channel) {
            Some(PageEndReason::Over) => return Err(PageEndReason::NotFound),
            Some(reason) => return Err(reason),
            None => {}
        }
        let plugin_ear = self.ear_of(&plugin);
        let desk = self.plugins.as_ref();
        let run = desk.and_then(|desk| desk.runs.current_run(&plugin));
        let (plugin_ear, run) = plugin_ear.zip(run).ok_or(PageEndReason::NotRunning)?;

        let view = self.next_id();
        let member = host::Member {
            id: user.0,
            name: self.name_of(user),
        };
        let opened = host::View {
            id: view,
            activity: id.0,
            member,
            language: open.language.clone(),
        };
        let ear = ear(&plugin);
        let told = plugin_ear.hear(News::Opened(opened, ear.clone()));
        told.map_err(|_| PageEndReason::Busy)?;
        let page = Page {
            activity: id,
            plugin: plugin.clone(),
            run,
            ear,
        };
        if let Some(desk) = &mut self.plugins {
            desk.pages.insert((session, view), page);
        }
        self.pages_changed(id, |pages| pages + 1);
        Ok(OpenedPage {
            view,
            user,
            plugin,
            ear: plugin_ear,
        })
    }

    /// Why somebody may not have a page of what runs in this channel, if they
    /// may not.
    fn may_not_have_page(&self, user: UserId, channel: ChannelId) -> Option<PageEndReason> {
        let place = self.d.channels.get(&channel);
        let (Some(place), Some(perm)) = (place, self.perm(user)) else {
            return Some(PageEndReason::Over);
        };
        let held = perm.in_channel(place, self.now);
        if !held.contains(Permissions::VIEW_CHANNEL) {
            return Some(PageEndReason::Over);
        }
        (!held.contains(takes_part(place.kind == ChannelKind::Voice)))
            .then_some(PageEndReason::NotAllowed)
    }

    /// Whoever served a page is done with it: its client closed it, or broke a
    /// rule. One that is over already is over.
    pub fn page_closed(&mut self, session: SessionId, view: u64, now: Timestamp) -> Outcome {
        self.begin(now);
        self.close_page((session, view), PageEndReason::Unspecified);
        self.finish()
    }

    /// Ends a page. The plugin hears of it now, whoever serves the page is told
    /// why.
    fn close_page(&mut self, page: PageKey, reason: PageEndReason) {
        let desk = self.plugins.as_mut();
        let Some(over) = desk.and_then(|desk| desk.pages.remove(&page)) else {
            return;
        };
        // A run that is over needs to hear nothing, and one that came after it
        // does not know the page.
        if let Some(ear) = self.ear_of(&over.plugin) {
            let _ = ear.hear(News::Closed(page.1));
        }
        over.ear.hear(PageNews::Ended(reason));
        self.pages_changed(over.activity, |pages| pages.saturating_sub(1));
    }

    fn close_pages(&mut self, reason: PageEndReason, is_one: impl Fn(&PluginDesk, &Page) -> bool) {
        let Some(desk) = &self.plugins else {
            return;
        };
        let pages = desk.pages.iter();
        let over: Vec<PageKey> = pages
            .filter(|(_, page)| is_one(desk, page))
            .map(|(page, _)| *page)
            .collect();
        for page in over {
            self.close_page(page, reason);
        }
    }

    /// The pages of an activity that is over.
    pub(super) fn pages_over(&mut self, activity: ActivityId) {
        self.close_pages(PageEndReason::Over, |_, page| page.activity == activity);
    }

    /// The run a plugin had is over, or something else became of it.
    pub(super) fn pages_restart(&mut self, plugin: &PluginId) {
        self.close_pages(PageEndReason::Restarted, |_, page| page.plugin == *plugin);
    }

    /// Ends the pages of runs nobody wants any more.
    pub(super) fn settle_pages(&mut self) {
        self.close_pages(PageEndReason::Restarted, |desk, page| {
            !desk.runs.is_current(&page.plugin, page.run)
        });
    }

    /// The pages of a session.
    fn pages_of(&self, session: SessionId) -> impl Iterator<Item = (&PageKey, &Page)> {
        let desk = self.plugins.iter();
        desk.flat_map(move |desk| desk.pages.range((session, 0)..=(session, u64::MAX)))
    }

    /// A session has ended, and its pages with it.
    pub(in crate::world) fn pages_of_gone(&mut self, session: SessionId) {
        let theirs: Vec<PageKey> = self.pages_of(session).map(|(page, _)| *page).collect();
        for page in theirs {
            self.close_page(page, PageEndReason::Over);
        }
    }

    /// What a lost permission in these channels means for the pages of a
    /// session.
    pub(in crate::world) fn revoke_pages(
        &mut self,
        session: SessionId,
        channels: &Scope<ChannelId>,
    ) {
        let Some(user) = self.session_user(session) else {
            return;
        };
        let lost: Vec<(PageKey, PageEndReason)> = self
            .pages_of(session)
            .filter_map(|(page, open)| {
                let channel = self.d.activities.get(&open.activity)?.channel;
                let affected = channels.contains(&channel);
                let lost = affected.then(|| self.may_not_have_page(user, channel))?;
                Some((*page, lost?))
            })
            .collect();
        for (page, reason) in lost {
            self.close_page(page, reason);
        }
    }
}
