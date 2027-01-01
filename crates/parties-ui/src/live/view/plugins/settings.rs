//! What is typed into the settings of a plugin and not saved.
//!
//! It belongs to one plugin of one session, and is held apart from the page:
//! it is still there when the page was left and is opened again, as a changed
//! role is. It goes when another plugin or another party is chosen, when the
//! plugin is gone or may not be managed any more, and with the session.

mod draft;

use parties_proto::v2::{PluginSetting, PluginSettingFault};

pub use draft::{Known, SettingsDraft, says_its_settings};

use super::{HeldPlugin, PluginsView};
use crate::live::effect::SaveNumber;
use crate::live::source::SessionKey;
use crate::model::{SettingChange, SettingFocus, SettingText};
use draft::find;

/// What came of a save the party did not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSaved {
    /// Nobody waits for it: the session is over.
    Nobodys,
    /// It is said under the field that is to blame.
    InField,
    /// Nothing on the page says it.
    Unsaid,
}

impl PluginsView {
    /// The plugin on show, with what is typed into its settings.
    fn edited(&mut self) -> Option<(&HeldPlugin, &mut SettingsDraft)> {
        let page = self.page.as_ref()?;
        let shown = page.shown()?;
        let id = &shown.plugin.info.id;
        let draft = self.draft.take();
        let draft = draft.filter(|draft| draft.session == page.session && draft.plugin == *id);
        let draft = draft.unwrap_or_else(|| SettingsDraft::new(page.session, id));
        Some((shown, self.draft.insert(draft)))
    }

    /// What is typed into the settings of this plugin.
    pub fn draft(&self, session: SessionKey, plugin: &str) -> Option<&SettingsDraft> {
        let draft = self.draft.as_ref();
        draft.filter(|draft| draft.session == session && draft.plugin == plugin)
    }

    /// Changes what is typed into a setting of this plugin, which is on show
    /// and has it.
    pub fn edit(
        &mut self,
        (plugin, key): (&str, &str),
        change: impl FnOnce(&PluginSetting, &mut SettingsDraft),
    ) {
        let Some((shown, draft)) = self.edited() else {
            return;
        };
        let setting = find(&shown.plugin.settings, key);
        if let Some(setting) = setting.filter(|_| draft.plugin == plugin) {
            change(setting, draft);
        }
        self.draft_follows();
    }

    /// The text input of a setting of this plugin holds something else now.
    pub fn typed(&mut self, name: (&str, &str), text: SettingText) {
        self.edit(name, |setting, draft| draft.set(setting, text));
    }

    /// Compares what is typed with what the party has now, as after every
    /// turn of the open page. `cut` leaves the roles the party has in a list
    /// of them.
    pub fn draft_meets(&mut self, cut: impl Fn(&str) -> Option<String>) {
        self.draft_follows();
        let shown = self.page.as_ref().and_then(|page| page.shown());
        if let (Some(held), Some(draft)) = (shown, &mut self.draft) {
            draft.meet(&held.plugin, cut);
        }
        self.draft_follows();
    }

    /// "Reset": what is typed is taken back.
    pub fn reset_draft(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.reset();
        }
        self.draft_follows();
    }

    /// Everything typed into the settings is dropped.
    pub fn drop_draft(&mut self) {
        self.draft = None;
    }

    /// A draft is that of the plugin on show, as soon as there is a list, and
    /// there is none without a change.
    pub(super) fn draft_follows(&mut self) {
        let page = self.page.as_ref().filter(|page| page.list.is_some());
        let is_over = |draft: &mut SettingsDraft| {
            let elsewhere = page.is_some_and(|page| {
                let chosen = page.shown().map(|held| &held.plugin.info.id);
                page.session != draft.session || chosen != Some(&draft.plugin)
            });
            elsewhere || draft.is_empty()
        };
        self.draft.take_if(is_over);
    }

    /// Sends the keyboard to the field of a setting of the plugin on show.
    pub fn send_to(&mut self, key: &str) {
        self.sent_to += 1;
        self.focus = Some(SettingFocus {
            number: self.sent_to,
            key: key.to_owned(),
        });
    }

    /// The setting the keyboard was sent to last.
    pub fn focus(&self) -> Option<&SettingFocus> {
        self.focus.as_ref()
    }

    /// Whether a save of the settings of this plugin is on its way.
    pub fn saves(&self, session: SessionKey, plugin: &str) -> bool {
        let under_way = self.under_way.get(&session);
        under_way.is_some_and(|under_way| under_way.saves(plugin))
    }

    /// Begins a save of what is typed, of which `change_of` says what is sent.
    /// `None` while another of this plugin is on its way.
    pub fn save(
        &mut self,
        session: SessionKey,
        plugin: &str,
        change_of: impl FnMut(&str) -> Option<SettingChange>,
    ) -> Option<SaveNumber> {
        let save = SaveNumber(self.last_save + 1);
        if !self.of(session).save_begins(plugin, save) {
            return None;
        }
        self.last_save += 1;
        if let Some((_, draft)) = self.edited() {
            draft.send(save, change_of);
        }
        Some(save)
    }

    /// The party took a save. The list on show says so until the next comes.
    pub fn saved(&mut self, session: SessionKey, plugin: &str, save: SaveNumber) {
        self.hear(session);
        self.of(session).save_ends(plugin, save);
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.session != session || draft.plugin != plugin {
            return;
        }
        let taken = draft.taken(save);
        let page = self.page.as_mut().filter(|page| page.session == session);
        let list = page.and_then(|page| page.list.as_mut());
        let mut list = list.into_iter().flatten();
        if let Some(held) = list.find(|held| held.plugin.info.id == plugin) {
            for (key, change) in taken {
                let mut settings = held.plugin.settings.iter_mut();
                if let Some(setting) = settings.find(|setting| setting.key == key) {
                    takes(setting, &change);
                }
            }
        }
        self.draft_follows();
    }

    /// The party did not take a save, or nobody knows whether it did. `about`
    /// is the setting it names, and why.
    pub fn not_saved(
        &mut self,
        session: SessionKey,
        plugin: &str,
        save: SaveNumber,
        about: Option<(&str, PluginSettingFault)>,
    ) -> NotSaved {
        self.hear(session);
        if !self.of(session).save_ends(plugin, save) {
            return NotSaved::Nobodys;
        }
        let draft = self.draft.as_mut();
        let draft = draft.filter(|draft| draft.session == session && draft.plugin == plugin);
        let stands = draft.is_some_and(|draft| draft.not_taken(save, about));
        match about.filter(|_| stands && self.front() == Some(session)) {
            Some((key, _)) => {
                self.send_to(key);
                NotSaved::InField
            }
            None => NotSaved::Unsaid,
        }
    }
}

/// What a list says of a setting after this change.
fn takes(setting: &mut PluginSetting, change: &SettingChange) {
    match change {
        // Which value that is only the next list says.
        SettingChange::Default => {
            setting.value.clear();
            setting.is_set = false;
        }
        SettingChange::Value(text) => {
            setting.is_set = true;
            setting.is_missing = false;
            if !text.is_secret() {
                setting.value = text.to_string();
            }
        }
    }
}
