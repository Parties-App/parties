//! What is typed into the settings of a plugin and not saved.
//!
//! It belongs to one plugin of one session, and is held apart from the page:
//! it is still there when the page was left and is opened again, as a changed
//! role is. It goes when another plugin or another party is chosen, when the
//! plugin is gone or may not be managed any more, and with the session.

use std::collections::BTreeMap;

use parties_plugin_api::manifest::SettingKind;
use parties_proto::limits::MAX_PLUGIN_SETTINGS;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{PluginSetting, PluginSettingFault, PluginSettingKind, PluginState};

use super::{HeldPlugin, PluginsView};
use crate::live::effect::SaveNumber;
use crate::live::source::SessionKey;
use crate::model::{SettingChange, SettingFocus, SettingRefused, SettingText};

/// The changes of one plugin that are not saved.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsDraft {
    pub session: SessionKey,
    pub plugin: String,
    /// By the key of the setting: no more than a plugin has.
    settings: BTreeMap<String, Drafted>,
}

/// What stands in the field of a setting in place of what the party has.
#[derive(Clone, Debug, PartialEq)]
pub struct Drafted {
    pub text: SettingText,
    pub refused: Option<SettingRefused>,
    /// Written in another way it is what the party has. The field keeps it, as
    /// somebody may be about to type on, until the party has something else.
    is_no_change: bool,
    /// What the save on its way took of it.
    sent: Option<Sent>,
}

#[derive(Clone, Debug, PartialEq)]
struct Sent {
    save: SaveNumber,
    /// What stood in the field.
    of: SettingText,
    /// The same, without the roles that were deleted since: what stands there
    /// for as long as the user changed nothing.
    text: SettingText,
    change: SettingChange,
}

/// Whether the text is one for this setting: a secret is no other text.
fn same_kind(setting: &PluginSetting, text: &SettingText) -> bool {
    let is_secret = setting.kind() == PluginSettingKind::Secret;
    setting.kind() != PluginSettingKind::Unspecified && is_secret == text.is_secret()
}

/// Whether what a setting may be is the same in both.
fn same_bounds(one: &PluginSetting, other: &PluginSetting) -> bool {
    let bounds = |setting: &PluginSetting| {
        let choices = setting.choices.iter().map(|choice| choice.value.clone());
        let numbers = (setting.least, setting.most, setting.step);
        let choices: Vec<String> = choices.collect();
        (setting.kind, setting.most_chars, numbers, choices)
    };
    bounds(one) == bounds(other)
}

/// Whether the party says of a plugin what can be set: it has read it.
pub fn says_its_settings(plugin: &ListedPlugin) -> bool {
    !matches!(
        plugin.info.state(),
        PluginState::Checking | PluginState::Unreadable | PluginState::InstallAgain
    ) || !plugin.settings.is_empty()
}

fn find<'a>(settings: &'a [PluginSetting], key: &str) -> Option<&'a PluginSetting> {
    settings.iter().find(|setting| setting.key == key)
}

/// Whether the party would keep this text as what it has.
fn is_kept_as(setting: &PluginSetting, text: &str) -> bool {
    let kept = SettingKind::of_listed(setting).map(|kind| kind.read(text));
    matches!(kept, Some(Ok(kept)) if kept == setting.value)
}

impl SettingsDraft {
    pub fn new(session: SessionKey, plugin: &str) -> Self {
        Self {
            session,
            plugin: plugin.to_owned(),
            settings: BTreeMap::new(),
        }
    }

    pub fn of(&self, key: &str) -> Option<&Drafted> {
        self.settings.get(key)
    }

    /// How many settings are changed.
    pub fn count(&self) -> usize {
        self.settings.len()
    }

    /// Something else stands in the field of a setting. What was wrong with
    /// the one before goes with it.
    pub fn set(&mut self, setting: &PluginSetting, text: SettingText) {
        let is_known = self.settings.contains_key(&setting.key);
        if !same_kind(setting, &text) || (!is_known && self.settings.len() >= MAX_PLUGIN_SETTINGS) {
            return;
        }
        let sent = self.settings.remove(&setting.key).and_then(|one| one.sent);
        // What the party has is about to be something else while a save is on
        // its way: what it has now is a change then.
        let compares = sent.is_none() && !text.is_secret();
        let drafted = Drafted {
            is_no_change: compares && is_kept_as(setting, &text),
            text,
            refused: None,
            sent,
        };
        self.settings.insert(setting.key.clone(), drafted);
    }

    /// The party, or the check before it is asked, does not take what stands
    /// in this field.
    pub fn refuse(&mut self, key: &str, fault: PluginSettingFault) {
        if let Some(drafted) = self.settings.get_mut(key) {
            let of = drafted.text.clone();
            drafted.refused = Some(SettingRefused { fault, of });
        }
    }

    /// The field shows what the party has again. Until a save on its way is
    /// over that is a change too, which is `as_it_is`.
    pub fn put_back(&mut self, setting: &PluginSetting, as_it_is: SettingText) {
        let is_sent = (self.settings.get(&setting.key)).is_some_and(|one| one.sent.is_some());
        if is_sent {
            self.set(setting, as_it_is);
        } else {
            self.settings.remove(&setting.key);
        }
    }

    /// Roles were deleted: they are chosen no more. `cut` gives a list of
    /// roles without them, and nothing for one that has none.
    pub fn without_roles(&mut self, key: &str, cut: impl Fn(&str) -> Option<String>) {
        let Some(drafted) = self.settings.get_mut(key) else {
            return;
        };
        let sent = drafted.sent.as_mut().map(|sent| &mut sent.text);
        for text in [Some(&mut drafted.text), sent].into_iter().flatten() {
            if let Some(left) = cut(text) {
                *text = SettingText::plain(left);
            }
        }
    }

    /// The focus left the field: one that says what the party has in other
    /// words shows it as the party does.
    pub fn leave(&mut self, key: &str) {
        let rests = |one: &Drafted| one.is_no_change && one.sent.is_none();
        if self.settings.get(key).is_some_and(rests) {
            self.settings.remove(key);
        }
    }

    /// A save takes these. What says nothing new goes: the field of a secret
    /// that was opened and left empty, and what the party has already.
    pub fn send(
        &mut self,
        save: SaveNumber,
        mut change_of: impl FnMut(&str) -> Option<SettingChange>,
    ) {
        self.settings.retain(|key, drafted| {
            let Some(change) = change_of(key) else {
                return false;
            };
            drafted.refused = None;
            drafted.sent = Some(Sent {
                save,
                of: drafted.text.clone(),
                text: drafted.text.clone(),
                change,
            });
            true
        });
    }

    /// The party took what this save sent. Gives it, for the list to say so
    /// until the next one comes. What was typed since stays.
    pub fn taken(&mut self, save: SaveNumber) -> Vec<(String, SettingChange)> {
        let mut taken = Vec::new();
        self.settings.retain(|key, drafted| {
            let Some(sent) = drafted.sent.take_if(|sent| sent.save == save) else {
                return true;
            };
            taken.push((key.clone(), sent.change));
            drafted.text != sent.text
        });
        taken
    }

    /// The party did not take this save, or nobody knows whether it did: all
    /// of it can be sent again. Whether the field of `key` still says what was
    /// sent; then that is refused for `fault`.
    pub fn not_taken(
        &mut self,
        save: SaveNumber,
        about: Option<(&str, PluginSettingFault)>,
    ) -> bool {
        let mut stands = false;
        for (key, drafted) in &mut self.settings {
            let Some(sent) = drafted.sent.take_if(|sent| sent.save == save) else {
                continue;
            };
            let fault = about.filter(|(named, _)| named == key);
            if let Some((_, fault)) = fault.filter(|_| drafted.text == sent.text) {
                drafted.refused = Some(SettingRefused { fault, of: sent.of });
                stands = true;
            }
        }
        stands
    }

    /// "Reset": what is on its way is shown, and else what the party has.
    pub fn reset(&mut self) {
        self.settings.retain(|_, drafted| {
            let Some(sent) = &drafted.sent else {
                return false;
            };
            drafted.text = sent.text.clone();
            drafted.refused = None;
            drafted.is_no_change = false;
            true
        });
    }

    /// A list came, which has `now` of the plugin where there was `before`. A
    /// change goes with its setting, and when it is none. While a plugin is
    /// read the party does not say what its settings are, and all stay.
    pub fn follow(&mut self, before: Option<&ListedPlugin>, now: &ListedPlugin) {
        if !says_its_settings(now) {
            return;
        }
        let before = before.map_or(&[][..], |plugin| &plugin.settings);
        self.settings.retain(|key, drafted| {
            let Some(setting) = find(&now.settings, key) else {
                return false;
            };
            if !same_kind(setting, &drafted.text) {
                return false;
            }
            let earlier = find(before, key);
            if earlier.is_some_and(|earlier| !same_bounds(earlier, setting)) {
                drafted.judge_again(setting);
            }
            // What is on its way may have come, or be from before it.
            if drafted.text.is_secret() || drafted.sent.is_some() {
                return true;
            }
            let is_kept = is_kept_as(setting, &drafted.text);
            let is_over = drafted.is_no_change && !is_kept;
            drafted.is_no_change = is_kept;
            !is_over && *drafted.text != *setting.value
        });
    }
}

impl Drafted {
    /// The plugin has other bounds for the setting: what was not right may be.
    fn judge_again(&mut self, setting: &PluginSetting) {
        let kind = SettingKind::of_listed(setting);
        let is_right = kind.is_some_and(|kind| kind.read(&self.text).is_ok());
        self.refused.take_if(|_| is_right);
    }
}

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
        self.edit(name, |setting, draft| {
            let is_open = text.is_secret() && setting.is_set;
            if *text == *setting.value && !is_open {
                draft.put_back(setting, text);
            } else {
                draft.set(setting, text);
            }
        });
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
            elsewhere || draft.settings.is_empty()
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
            let before = held.plugin.clone();
            for (key, change) in taken {
                let mut settings = held.plugin.settings.iter_mut();
                if let Some(setting) = settings.find(|setting| setting.key == key) {
                    takes(setting, &change);
                }
            }
            draft.follow(Some(&before), &held.plugin);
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
