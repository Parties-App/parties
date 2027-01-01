//! What the window holds of the plugins of the party in front, and what is
//! under way for those of every party.
//!
//! The list is held only while its page is open. What was asked for goes on
//! when the page is left or another party comes to the front, so it is held
//! apart from the page, by session: a page that is opened meanwhile shows it,
//! no second press asks twice, and a session has one list on its way whoever
//! opens and closes the page. It goes with its answer, or with the session.

mod adding;
mod settings;
mod under_way;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use parties_core::limits::plugin_admin::PLUGIN_LIST_INTERVAL;
use parties_core::{PluginFile, PluginList};
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2;

pub use self::adding::{Adding, AddingBook, AddingStep, NotAdded};
pub use self::settings::{Known, NotSaved, SettingsDraft, says_its_settings};
use self::under_way::UnderWay;
pub use self::under_way::{PluginWish, WishAnswered};
use super::{ViewState, stays_or_next};
use crate::live::effect::{ListNumber, NamedPlugin, PluginAsk, PluginCall};
use crate::live::source::{SessionKey, Sources};
use crate::model::{SettingFocus, SettingName};

/// Below this a plugin that is tried again starts "in a moment".
pub const SOON_MS: i64 = 60_000;

/// The window's own part of the plugins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginsView {
    /// The number of the last list that was asked for, of any party. It never
    /// begins again, so that a late answer finds nothing of its number.
    last: u64,
    pub page: Option<PluginsPage>,
    /// What waits for an answer, by the session that was asked: no more of
    /// them than there are sessions ([`Self::follow_sessions`]).
    under_way: BTreeMap<SessionKey, UnderWay>,
    /// What is added from a file.
    pub adding: AddingBook,
    /// What is typed into the settings of one plugin and not saved.
    draft: Option<SettingsDraft>,
    /// The number of the last save of settings, of any party.
    last_save: u64,
    /// The setting the keyboard was sent to last, and how often it was sent to
    /// any.
    focus: Option<SettingFocus>,
    sent_to: u64,
    /// The setting whose list of choices is open, and what they were when it
    /// was opened.
    pub choosing: Option<(SettingName, Vec<String>)>,
}

/// The page, as long as it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginsPage {
    pub session: SessionKey,
    /// `None` until a list came.
    pub list: Option<Vec<HeldPlugin>>,
    /// No list came, and the last one that was asked for failed.
    pub failed: bool,
    /// The list is, or may be, older than what the party has: one is asked
    /// for as soon as none is on its way.
    behind: bool,
    /// Somebody looks at it, and the party can be reached.
    awake: bool,
    /// When the list is asked for again.
    due_at: Option<i64>,
    /// Up to when the texts that name a time are what they should be.
    told_at: i64,
    /// The plugins that ran when the list was asked for.
    running: Arc<BTreeMap<String, Arc<v2::Plugin>>>,
    /// The plugin the detail is about: one of the list, for as long as there
    /// is any.
    chosen: Option<String>,
}

/// A plugin of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldPlugin {
    pub plugin: ListedPlugin,
    /// When it is tried again, by the clock of this computer.
    pub starts_at: Option<i64>,
}

impl PluginsPage {
    fn new(session: SessionKey) -> Self {
        Self {
            session,
            list: None,
            failed: false,
            behind: true,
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

    /// The plugin the detail is about.
    pub fn shown(&self) -> Option<&HeldPlugin> {
        self.plugin(self.chosen.as_deref()?)
    }

    /// Chooses a plugin of the list.
    fn choose(&mut self, id: &str) {
        if self.plugin(id).is_some() {
            self.chosen = Some(id.to_owned());
        }
    }

    /// Another list stands in place of `before`. The choice stays with its
    /// plugin; when that is gone, the next one is chosen, or else the one
    /// before it.
    fn follow_choice(&mut self, before: &[HeldPlugin]) {
        let id = |held: &HeldPlugin| held.plugin.info.id.clone();
        let before: Vec<String> = before.iter().map(id).collect();
        let is_there = |id: &String| self.plugin(id).is_some();
        let chosen = self.chosen.as_ref();
        let chosen = chosen.and_then(|chosen| stays_or_next(&before, chosen, is_there));
        let first = self.list.iter().flatten().next();
        self.chosen = chosen.or_else(|| first.map(id));
    }

    /// Whether a list is to be asked for: the page is in view and has none, or
    /// an older one than the party.
    fn is_behind(&mut self, awake: bool, running: &Arc<BTreeMap<String, Arc<v2::Plugin>>>) -> bool {
        // Nobody looked, so nothing was followed.
        self.behind |= awake && !self.awake;
        self.awake = awake;
        if !Arc::ptr_eq(&self.running, running) {
            self.running = Arc::clone(running);
            self.behind = true;
        }
        awake && self.behind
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
    /// from another: the first is kept. So is a setting.
    fn take(&mut self, plugins: Vec<ListedPlugin>, now_ms: i64) {
        let mut ids = BTreeSet::new();
        let plugins = plugins.into_iter().filter(|plugin| {
            let id = &plugin.info.id;
            !id.is_empty() && ids.insert(id.clone())
        });
        let held = plugins.map(|mut plugin| {
            let mut keys = BTreeSet::new();
            (plugin.settings).retain(|setting| keys.insert(setting.key.clone()));
            let wait = i64::try_from(plugin.info.retry_in_ms).unwrap_or(i64::MAX);
            HeldPlugin {
                starts_at: (wait > 0).then(|| now_ms.saturating_add(wait)),
                plugin,
            }
        });
        let before = self.list.replace(held.collect()).unwrap_or_default();
        self.failed = false;
        self.follow_choice(&before);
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
    pub fn open_page(&mut self, session: SessionKey) {
        self.leave_page();
        self.page = Some(PluginsPage::new(session));
    }

    /// The page is not open any more: nothing is held of it, and no list will
    /// say what came of a change that was taken.
    pub fn leave_page(&mut self) {
        self.focus = None;
        let left = self.page.take();
        if let Some(draft) = self.draft.as_mut().filter(|_| left.is_some()) {
            draft.leave_all();
        }
        let under_way = left.and_then(|page| self.under_way.get_mut(&page.session));
        if let Some(under_way) = under_way {
            under_way.told();
        }
    }

    /// Nothing is held for a session that is over, nor for one that has
    /// nothing under way.
    pub fn follow_sessions(&mut self, sources: &Sources) {
        self.under_way.retain(|key, under_way| {
            !under_way.is_empty() && sources.sessions.iter().any(|one| one.key == *key)
        });
        self.adding.follow_sessions(sources);
        self.draft.take_if(|draft| {
            let mut sessions = sources.sessions.iter();
            let session = sessions.find(|one| one.key == draft.session);
            !session.is_some_and(|session| session.data.manages_plugins())
        });
    }

    fn of(&mut self, session: SessionKey) -> &mut UnderWay {
        self.under_way.entry(session).or_default()
    }

    /// The page, when it is that of this session.
    fn page_of(&mut self, session: SessionKey) -> Option<&mut PluginsPage> {
        self.page.as_mut().filter(|page| page.session == session)
    }

    /// What there is to do after a turn: a list is asked for when the page is
    /// behind the party, one at a time.
    pub fn follow(
        &mut self,
        awake: bool,
        running: &Arc<BTreeMap<String, Arc<v2::Plugin>>>,
    ) -> Option<PluginAsk> {
        let page = self.page.as_mut()?;
        let is_behind = page.is_behind(awake, running);
        let session = page.session;
        let under_way = self.under_way.entry(session).or_default();
        if !is_behind || under_way.waits_for_a_list() {
            return None;
        }
        page.behind = false;
        page.due_at = None;
        self.last += 1;
        under_way.list_begins(self.last);
        Some(PluginAsk {
            session,
            call: PluginCall::List(ListNumber(self.last)),
        })
    }

    /// Chooses a plugin of the list. What was typed for another is dropped.
    pub fn choose(&mut self, id: &str) {
        if let Some(page) = &mut self.page {
            page.choose(id);
        }
        self.draft_follows();
    }

    /// The session whose page is open.
    pub fn front(&self) -> Option<SessionKey> {
        self.page.as_ref().map(|page| page.session)
    }

    /// When there is something to do or to say by itself.
    pub fn next_due(&self) -> Option<i64> {
        let page = self.page.as_ref().filter(|page| page.awake);
        let looks = page.and_then(|page| page.due_at.into_iter().chain(page.next_soon()).min());
        let says = self.adding.next_due(self.front());
        looks.into_iter().chain(says).min()
    }

    /// What was not added, where no page shows it.
    pub fn take_unseen(&mut self) -> Vec<NotAdded> {
        self.adding.take_unseen(self.front())
    }

    /// What is asked anew, where no page shows it.
    pub fn take_untold(&mut self) -> Vec<Arc<PluginFile>> {
        self.adding.take_untold(self.front())
    }

    /// The time went on.
    pub fn tick(&mut self, now_ms: i64) {
        self.adding.tick(now_ms);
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
    /// meanwhile says nothing, and neither does one nobody waits for, or one
    /// of another party than that on show.
    pub fn listed(
        &mut self,
        session: SessionKey,
        number: ListNumber,
        plugins: Option<PluginList>,
        now_ms: i64,
    ) {
        let page = self.page.as_mut().filter(|page| page.session == session);
        let Some(under_way) = self.under_way.get_mut(&session) else {
            return;
        };
        let is_now = under_way.list_ends(number.0) == Some(true);
        let Some(page) = page.filter(|_| is_now) else {
            return;
        };
        page.looked(now_ms);
        match plugins {
            Some(list) => {
                let draft = self.draft.as_mut().filter(|draft| draft.session == session);
                let draft = draft.map(|draft| {
                    draft.list_came();
                    &*draft
                });
                let is_first = page.list.is_none();
                page.take(list.plugins, now_ms);
                if let Some(draft) = draft.filter(|_| is_first) {
                    page.choose(&draft.plugin);
                }
                if let Some(added) = self.adding.take_added(session).filter(|_| draft.is_none()) {
                    page.choose(&added);
                }
                let there = page.list.iter().flatten();
                under_way.only(there.map(|held| &held.plugin.info));
            }
            // The page is behind when it was opened again meanwhile: then the
            // next list is asked for at once.
            None => page.failed = page.list.is_none() && !page.behind,
        }
        under_way.told();
        self.draft_follows();
    }

    /// Nobody asks for this list: the next turn does.
    pub fn list_not_asked(&mut self, session: SessionKey, number: ListNumber) {
        let waited = self.of(session).list_ends(number.0).is_some();
        if let Some(page) = self.page_of(session).filter(|_| waited) {
            page.behind = true;
        }
    }

    /// What is under way for a plugin.
    pub fn under_way(&self, session: SessionKey, plugin: &str) -> Option<PluginWish> {
        self.under_way.get(&session)?.change(plugin)
    }

    /// Begins a change. `false` while another of this plugin is under way:
    /// then nothing is to be asked for.
    #[must_use]
    pub fn begin(&mut self, session: SessionKey, plugin: &str, what: PluginWish) -> bool {
        self.of(session).begin(plugin, what)
    }

    /// Nobody makes this change.
    pub fn never_began(&mut self, session: SessionKey, plugin: &str) {
        self.of(session).end(plugin);
    }

    /// The party answered a change. What it took stays under way until the
    /// list says so, and is over at once where nobody sees the list. `false`
    /// when nobody waits for it: the session is over.
    pub fn answered(&mut self, session: SessionKey, plugin: &str, taken: bool) -> bool {
        let is_open = self.hear(session);
        let Some(what) = taken.then(|| self.of(session).taken(plugin)).flatten() else {
            return self.of(session).end(plugin);
        };
        if what == PluginWish::Remove {
            self.of(session).without(plugin);
        }
        if is_open {
            self.fold(plugin, what);
        } else {
            self.of(session).end(plugin);
        }
        true
    }

    /// A change of this session was answered: every list that was asked for is
    /// from before it. Whether the page of the session is open.
    pub fn hear(&mut self, session: SessionKey) -> bool {
        self.of(session).hear();
        let page = self.page_of(session);
        page.map(|page| page.behind = true).is_some()
    }

    /// What the list of the open page will say of a change that was taken, for
    /// as long as the next one does not come.
    fn fold(&mut self, plugin: &str, what: PluginWish) {
        let Some(page) = self.page.as_mut() else {
            return;
        };
        let Some(list) = page.list.as_mut() else {
            return;
        };
        match what {
            PluginWish::Remove => {
                let before = list.clone();
                list.retain(|held| held.plugin.info.id != plugin);
                page.follow_choice(&before);
                self.draft_follows();
            }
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
        self.under_way.get(&session)?.wished(plugin)
    }

    /// Lets a plugin work in these channels, of those the user sees. Gives
    /// what is to be sent now: nothing while an earlier wish is on its way,
    /// whose answer sends this one.
    pub fn set_channels(
        &mut self,
        session: SessionKey,
        plugin: &NamedPlugin,
        channels: BTreeSet<u64>,
    ) -> Option<BTreeSet<u64>> {
        self.of(session).wish(plugin, channels)
    }

    /// The party took the channels of a plugin, or did not. What it refused is
    /// not asked for again.
    pub fn channels_answered(
        &mut self,
        session: SessionKey,
        plugin: &str,
        taken: Option<&[u64]>,
    ) -> WishAnswered {
        let is_open = self.hear(session);
        let answered = (self.of(session)).wish_answered(plugin, taken.is_some(), is_open);
        if let (Some(taken), WishAnswered::Over) = (taken, &answered) {
            let list = self.page_of(session).and_then(|page| page.list.as_mut());
            let mut list = list.into_iter().flatten();
            if let Some(held) = list.find(|held| held.plugin.info.id == plugin) {
                held.plugin.info.channel_ids = taken.to_vec();
            }
        }
        answered
    }
}

impl ViewState {
    /// Nobody makes this call, and nothing will be said of it: what waits for
    /// its answer waits no longer.
    pub(super) fn plugins_not_asked(&mut self, ask: &PluginAsk) {
        let plugins = &mut self.admin.plugins;
        match &ask.call {
            PluginCall::List(number) => plugins.list_not_asked(ask.session, *number),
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
            PluginCall::Configure { plugin, save, .. } => {
                plugins.not_saved(ask.session, &plugin.id, *save, None);
            }
            PluginCall::Adding(number, _) => {
                plugins.adding.end(ask.session, *number);
            }
            PluginCall::StartActivity(start) => {
                self.activities.end_start(start.number);
            }
            PluginCall::EndActivity(end) => {
                self.activities.end_answered(ask.session, end.activity);
            }
        }
    }
}
