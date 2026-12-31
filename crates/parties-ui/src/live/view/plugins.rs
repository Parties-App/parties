//! What the window holds of the plugins of the party in front, and what of
//! them is under way.
//!
//! The list is held only while its page is open. What was asked for goes on
//! when the page is left, so what is under way is held apart from it: a page
//! that is opened meanwhile shows it, and no second press asks twice.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use parties_core::PluginList;
use parties_core::limits::plugin_admin::PLUGIN_LIST_INTERVAL;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2;

use super::ViewState;
use crate::live::effect::{ListFor, NamedPlugin, PluginAsk, PluginCall};
use crate::live::source::SessionKey;

/// Below this a plugin that is tried again starts "in a moment".
pub const SOON_MS: i64 = 60_000;

/// The window's own part of the plugins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginsView {
    /// The number of the last page: an answer names the page it is for.
    last: u32,
    pub page: Option<PluginsPage>,
    changes: Vec<PluginChange>,
    wishes: Vec<ChannelWish>,
}

/// The page, as long as it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginsPage {
    number: u32,
    pub session: SessionKey,
    /// `None` until a list came.
    pub list: Option<Vec<HeldPlugin>>,
    /// No list came, and the last one that was asked for failed.
    pub failed: bool,
    /// A list is on its way.
    loading: bool,
    /// The list is, or may be, older than what the party has: one is asked
    /// for as soon as none is on its way.
    behind: bool,
    /// How many answers to changes came while the page was open.
    heard: u64,
    /// Somebody looks at it, and the party can be reached.
    awake: bool,
    /// When the list is asked for again.
    due_at: Option<i64>,
    /// Up to when the texts that name a time are what they should be.
    told_at: i64,
    /// The plugins that ran when the list was asked for.
    running: Arc<BTreeMap<String, Arc<v2::Plugin>>>,
    /// The plugin that was chosen. The first is shown while it is not in the
    /// list.
    pub chosen: Option<String>,
}

/// A plugin of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldPlugin {
    pub plugin: ListedPlugin,
    /// When it is tried again, by the clock of this computer.
    pub starts_at: Option<i64>,
}

/// What was asked for a plugin, until a list says what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PluginChange {
    session: SessionKey,
    plugin: String,
    what: PluginWish,
    /// The party did it. The list that says so is on its way.
    taken: bool,
}

/// What is under way for a plugin: one thing at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginWish {
    Turn(bool),
    Approve,
    Remove,
}

/// Where a plugin is to work, as the switches of the dialog stand. The newest
/// wish is sent when the one before it was answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChannelWish {
    session: SessionKey,
    plugin: NamedPlugin,
    channels: BTreeSet<u64>,
    /// The switches as they stood when they were last sent.
    sent: BTreeSet<u64>,
    /// As in [`PluginChange`].
    taken: bool,
}

impl PluginsPage {
    fn new(number: u32, session: SessionKey) -> Self {
        Self {
            number,
            session,
            list: None,
            failed: false,
            loading: false,
            behind: true,
            heard: 0,
            awake: false,
            due_at: None,
            told_at: i64::MIN,
            running: Arc::default(),
            chosen: None,
        }
    }

    /// A plugin of the list, by its id.
    pub fn plugin(&self, id: &str) -> Option<&HeldPlugin> {
        let mut list = self.list.iter().flatten();
        list.find(|held| held.plugin.info.id == id)
    }

    /// The plugin the detail is about: the one that was chosen, else the
    /// first.
    pub fn shown(&self) -> Option<&HeldPlugin> {
        let chosen = self.chosen.as_deref().and_then(|id| self.plugin(id));
        chosen.or_else(|| self.list.as_ref()?.first())
    }

    /// What there is to do after a turn: a list is asked for when the page is
    /// in view and has none, or an older one than the party.
    pub fn follow(
        &mut self,
        awake: bool,
        running: &Arc<BTreeMap<String, Arc<v2::Plugin>>>,
    ) -> Option<PluginAsk> {
        // Nobody looked, so nothing was followed.
        self.behind |= awake && !self.awake;
        self.awake = awake;
        if !Arc::ptr_eq(&self.running, running) {
            self.running = Arc::clone(running);
            self.behind = true;
        }
        if !awake || self.loading || !self.behind {
            return None;
        }
        self.behind = false;
        self.loading = true;
        self.due_at = None;
        Some(PluginAsk {
            session: self.session,
            call: PluginCall::List(ListFor {
                page: self.number,
                heard: self.heard,
            }),
        })
    }

    /// "Try again".
    pub fn load(&mut self) {
        self.failed = false;
        self.behind = true;
    }

    /// The next look is due so long after this one ended.
    fn looked(&mut self, now_ms: i64) {
        let interval = i64::try_from(PLUGIN_LIST_INTERVAL.as_millis()).unwrap_or(i64::MAX);
        self.due_at = Some(now_ms.saturating_add(interval));
        self.told_at = now_ms;
    }

    /// Takes a list. A plugin that comes twice, or has no id, cannot be told
    /// from another: the first is kept.
    fn take(&mut self, plugins: Vec<ListedPlugin>, now_ms: i64) {
        let mut ids = BTreeSet::new();
        let plugins = plugins.into_iter().filter(|plugin| {
            let id = &plugin.info.id;
            !id.is_empty() && ids.insert(id.clone())
        });
        let held = plugins.map(|plugin| {
            let wait = i64::try_from(plugin.info.retry_in_ms).unwrap_or(i64::MAX);
            HeldPlugin {
                starts_at: (wait > 0).then(|| now_ms.saturating_add(wait)),
                plugin,
            }
        });
        self.list = Some(held.collect());
        self.failed = false;
    }

    /// When a plugin that is tried again starts so soon that the time is not
    /// named any more.
    fn next_soon(&self) -> Option<i64> {
        let starts = self.list.iter().flatten().filter_map(|held| held.starts_at);
        starts
            .map(|at| at.saturating_sub(SOON_MS - 1))
            .filter(|at| *at > self.told_at)
            .min()
    }
}

impl PluginsView {
    /// Opens the page for the party of a session.
    pub fn open_page(&mut self, session: SessionKey) -> &mut PluginsPage {
        self.last = self.last.wrapping_add(1);
        self.page.insert(PluginsPage::new(self.last, session))
    }

    /// The page is not open any more: nothing is held of it.
    pub fn leave_page(&mut self) {
        self.page = None;
        self.told(None);
    }

    /// What was taken is not waited for any more: a list of this session says
    /// how things are, or none will. `None`: of every session.
    fn told(&mut self, session: Option<SessionKey>) {
        let waits = |taken: bool, of: SessionKey| !taken || session.is_some_and(|one| one != of);
        self.changes.retain(|one| waits(one.taken, one.session));
        self.wishes.retain(|one| waits(one.taken, one.session));
    }

    /// When the page has something to do by itself.
    pub fn next_due(&self) -> Option<i64> {
        let page = self.page.as_ref().filter(|page| page.awake)?;
        page.due_at.into_iter().chain(page.next_soon()).min()
    }

    /// The time went on.
    pub fn tick(&mut self, now_ms: i64) {
        let Some(page) = self.page.as_mut().filter(|page| page.awake) else {
            return;
        };
        page.told_at = page.told_at.max(now_ms);
        if page.due_at.is_some_and(|at| at <= now_ms) {
            page.due_at = None;
            page.behind = true;
        }
    }

    /// A list came, or did not. One from before a change that was answered
    /// meanwhile says nothing, and neither does one for a page that is gone.
    pub fn listed(&mut self, whom: ListFor, plugins: Option<PluginList>, now_ms: i64) {
        let Some(page) = self.page.as_mut().filter(|page| page.number == whom.page) else {
            return;
        };
        page.loading = false;
        if page.heard != whom.heard {
            return;
        }
        page.looked(now_ms);
        match plugins {
            Some(list) => page.take(list.plugins, now_ms),
            None => page.failed = page.list.is_none(),
        }
        let session = page.session;
        self.told(Some(session));
    }

    /// Nobody asks for this list: the next turn does.
    pub fn list_not_asked(&mut self, whom: ListFor) {
        if let Some(page) = self.page.as_mut().filter(|page| page.number == whom.page) {
            page.loading = false;
            page.behind = true;
        }
    }

    /// What is under way for a plugin.
    pub fn under_way(&self, session: SessionKey, plugin: &str) -> Option<PluginWish> {
        let mut changes = self.changes.iter();
        changes
            .find(|one| one.session == session && one.plugin == plugin)
            .map(|one| one.what)
    }

    /// Begins a change. `false` while another of this plugin is under way:
    /// then nothing is to be asked for.
    #[must_use]
    pub fn begin(&mut self, session: SessionKey, plugin: &str, what: PluginWish) -> bool {
        if self.under_way(session, plugin).is_some() {
            return false;
        }
        self.changes.push(PluginChange {
            session,
            plugin: plugin.to_owned(),
            what,
            taken: false,
        });
        true
    }

    /// Nobody makes this change.
    pub fn never_began(&mut self, session: SessionKey, plugin: &str) {
        self.changes
            .retain(|one| one.session != session || one.plugin != plugin);
    }

    /// The party answered a change. What it took stays under way until the
    /// list says so, and is over at once where nobody sees the list.
    pub fn answered(&mut self, session: SessionKey, plugin: &str, taken: bool) {
        let is_open = self.hear(session);
        let mut changes = self.changes.iter_mut();
        match changes.find(|one| one.session == session && one.plugin == plugin) {
            Some(change) if taken && is_open => {
                change.taken = true;
                let what = change.what;
                self.fold(plugin, what);
            }
            _ => self.never_began(session, plugin),
        }
    }

    /// A change of this session was answered: the list of its page is from
    /// before it. Whether that page is open.
    fn hear(&mut self, session: SessionKey) -> bool {
        let page = self.page.as_mut().filter(|page| page.session == session);
        page.map(|page| {
            page.heard += 1;
            page.behind = true;
        })
        .is_some()
    }

    /// What the list of the open page will say of a change that was taken, for
    /// as long as the next one does not come.
    fn fold(&mut self, plugin: &str, what: PluginWish) {
        let Some(list) = self.page.as_mut().and_then(|page| page.list.as_mut()) else {
            return;
        };
        match what {
            PluginWish::Remove => list.retain(|held| held.plugin.info.id != plugin),
            PluginWish::Turn(on) => {
                let mut list = list.iter_mut();
                if let Some(held) = list.find(|held| held.plugin.info.id == plugin) {
                    held.plugin.info.enabled = on;
                }
            }
            PluginWish::Approve => {}
        }
    }

    /// Where a plugin is to work, while that is under way.
    pub fn wished(&self, session: SessionKey, plugin: &str) -> Option<&BTreeSet<u64>> {
        self.wish(session, plugin).map(|wish| &wish.channels)
    }

    fn wish(&self, session: SessionKey, plugin: &str) -> Option<&ChannelWish> {
        let mut wishes = self.wishes.iter();
        wishes.find(|one| one.session == session && one.plugin.id == plugin)
    }

    /// Lets a plugin work in these channels, of those the user sees. Gives
    /// what is to be sent now: nothing while an earlier wish is on its way,
    /// whose answer sends this one.
    pub fn set_channels(
        &mut self,
        session: SessionKey,
        plugin: NamedPlugin,
        channels: BTreeSet<u64>,
    ) -> Option<BTreeSet<u64>> {
        let mut wishes = self.wishes.iter_mut();
        let held = wishes.find(|one| one.session == session && one.plugin.id == plugin.id);
        if let Some(wish) = held {
            wish.channels.clone_from(&channels);
            if !wish.taken {
                return None;
            }
            wish.taken = false;
            wish.sent.clone_from(&channels);
            return Some(channels);
        }
        self.wishes.push(ChannelWish {
            session,
            plugin,
            channels: channels.clone(),
            sent: channels.clone(),
            taken: false,
        });
        Some(channels)
    }

    /// The party took the channels of a plugin, or did not. Gives what the
    /// switches say by now, when that is something else than it was asked
    /// for. What it refused is not asked for again.
    pub fn channels_answered(
        &mut self,
        session: SessionKey,
        plugin: &str,
        taken: Option<&[u64]>,
    ) -> Option<BTreeSet<u64>> {
        let is_open = self.hear(session);
        let place = (self.wishes.iter())
            .position(|one| one.session == session && one.plugin.id == plugin)?;
        let Some(taken) = taken else {
            self.wishes.swap_remove(place);
            return None;
        };
        let wish = &mut self.wishes[place];
        if wish.channels != wish.sent {
            wish.sent.clone_from(&wish.channels);
            return Some(wish.channels.clone());
        }
        wish.taken = true;
        if !is_open {
            self.wishes.swap_remove(place);
        }
        let page = self.page.as_mut().filter(|page| page.session == session);
        let mut list = page
            .and_then(|page| page.list.as_mut())
            .into_iter()
            .flatten();
        if let Some(held) = list.find(|held| held.plugin.info.id == plugin) {
            held.plugin.info.channel_ids = taken.to_vec();
        }
        None
    }
}

impl ViewState {
    /// Nobody makes this call, and nothing will be said of it: what waits for
    /// its answer waits no longer.
    pub(super) fn plugins_not_asked(&mut self, ask: &PluginAsk) {
        let plugins = &mut self.admin.plugins;
        match &ask.call {
            PluginCall::List(whom) => plugins.list_not_asked(*whom),
            PluginCall::Turn { plugin, .. }
            | PluginCall::Approve { plugin, .. }
            | PluginCall::Remove { plugin, .. } => plugins.never_began(ask.session, &plugin.id),
            PluginCall::TurnOff(asked) => {
                for plugin in asked {
                    plugins.never_began(ask.session, &plugin.id);
                }
            }
            PluginCall::SetChannels { plugin, .. } => {
                plugins.channels_answered(ask.session, &plugin.id, None);
            }
        }
    }
}
