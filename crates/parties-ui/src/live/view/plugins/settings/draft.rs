//! What stands in the fields of the settings in place of what the party has.
//!
//! Whether that is a change is asked in one place ([`Known::change`]), with
//! the rule the save and the bar have ([`setting_change`]). A draft keeps what
//! it was compared with last: so it can be told from a new list what became of
//! it, also when the page was left or the plugin was read anew meanwhile.

use std::collections::BTreeMap;
use std::mem::discriminant;

use parties_plugin_api::manifest::{SettingKind, ValueError};
use parties_proto::limits::MAX_PLUGIN_SETTINGS;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{PluginSetting, PluginSettingFault, PluginState};

use crate::live::effect::SaveNumber;
use crate::live::source::SessionKey;
use crate::model::{SettingChange, SettingRefused, SettingText, setting_change};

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
    /// What the text was compared with last.
    known: Known,
    /// What is known of the last save of it.
    last: LastSave,
    /// Nobody is in the field since this was typed.
    is_left: bool,
    /// What the save on its way took of it.
    sent: Option<Sent>,
}

/// What a setting may be, and what the party has for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub kind: SettingKind,
    /// The value, without the roles that are gone, and empty for a secret.
    pub saved: String,
    pub is_set: bool,
}

/// What is known of the last save of a draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastSave {
    /// What came of it, or there was none.
    Over,
    /// Nothing: the answer got lost. What the party has only the next list
    /// says, and until then any text may be a change.
    Lost,
    /// That list came, and the draft is to be compared with it.
    Listed,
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

/// Whether the party says of a plugin what can be set: it has read it.
pub fn says_its_settings(plugin: &ListedPlugin) -> bool {
    !matches!(
        plugin.info.state(),
        PluginState::Checking | PluginState::Unreadable | PluginState::InstallAgain
    ) || !plugin.settings.is_empty()
}

pub(super) fn find<'a>(settings: &'a [PluginSetting], key: &str) -> Option<&'a PluginSetting> {
    settings.iter().find(|setting| setting.key == key)
}

/// Whether what a setting of this kind may be is the same in both. What a
/// choice is called is no matter.
fn same_bounds(one: &SettingKind, other: &SettingKind) -> bool {
    match (one, other) {
        (SettingKind::Text { most, .. }, SettingKind::Text { most: now, .. })
        | (SettingKind::Secret { most }, SettingKind::Secret { most: now }) => most == now,
        (
            SettingKind::Number {
                least, most, step, ..
            },
            SettingKind::Number {
                least: now_least,
                most: now_most,
                step: now_step,
                ..
            },
        ) => (least, most, step) == (now_least, now_most, now_step),
        (SettingKind::Choice { choices, .. }, SettingKind::Choice { choices: now, .. }) => {
            let (values, now) = (choices.iter(), now.iter());
            values
                .map(|choice| &choice.value)
                .eq(now.map(|choice| &choice.value))
        }
        _ => discriminant(one) == discriminant(other),
    }
}

impl Known {
    /// As the party lists it. `cut` gives a list of roles without those that
    /// are gone, and nothing for one that has none. `None` for a kind this
    /// version does not know.
    pub fn of(setting: &PluginSetting, cut: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let kind = SettingKind::of_listed(setting)?;
        let value = &setting.value;
        let saved = match kind {
            // A server that says one all the same is not shown.
            SettingKind::Secret { .. } => String::new(),
            SettingKind::Roles => cut(value).unwrap_or_else(|| value.clone()),
            _ => value.clone(),
        };
        Some(Self {
            kind,
            saved,
            is_set: setting.is_set,
        })
    }

    pub const fn is_secret(&self) -> bool {
        matches!(self.kind, SettingKind::Secret { .. })
    }

    /// What a save would send for this text.
    fn change(&self, text: &SettingText) -> Result<Option<SettingChange>, ValueError> {
        setting_change(&self.kind, (&self.saved, self.is_set), text)
    }

    /// The party took this change.
    fn takes(&mut self, change: &SettingChange) {
        self.is_set = matches!(change, SettingChange::Value(_));
        self.saved = match change {
            SettingChange::Value(text) if !self.is_secret() => text.to_string(),
            // Which value the plugin has for it only the next list says.
            SettingChange::Value(_) | SettingChange::Default => String::new(),
        };
    }
}

impl Drafted {
    fn is_change(&self) -> bool {
        self.is_unsure() || self.known.change(&self.text) != Ok(None)
    }

    /// Whether nobody knows if it is a change. An empty field of a secret is
    /// none, whatever the party has.
    fn is_unsure(&self) -> bool {
        self.last != LastSave::Over && !self.text.is_secret()
    }

    /// Whether the field shows nothing but what the party has. That of a
    /// secret that is there is open, and would not be without a draft.
    fn is_same(&self) -> bool {
        let is_open = self.text.is_secret() && self.known.is_set;
        !is_open && *self.text == *self.known.saved
    }

    /// Roles were deleted: they are chosen no more.
    fn without_roles(&mut self, cut: impl Fn(&str) -> Option<String>) {
        if self.known.kind != SettingKind::Roles {
            return;
        }
        let sent = self.sent.as_mut().map(|sent| &mut sent.text);
        for text in [Some(&mut self.text), sent].into_iter().flatten() {
            if let Some(left) = cut(text) {
                *text = SettingText::plain(left);
            }
        }
        if let Some(left) = cut(&self.known.saved) {
            self.known.saved = left;
        }
    }

    /// The party has this by now. Whether the draft stays: it goes when it was
    /// typed for another kind, and when there is no change in it that somebody
    /// made or may be about to make.
    fn meets(&mut self, now: Known) -> bool {
        if discriminant(&now.kind) != discriminant(&self.known.kind) {
            return false;
        }
        let was_change = self.sent.is_some() || self.is_change();
        let has_other_bounds = !same_bounds(&now.kind, &self.known.kind);
        self.known = now;
        if self.last == LastSave::Listed {
            self.last = LastSave::Over;
        }
        if has_other_bounds {
            self.judge_again();
        }
        self.stays() && (was_change || !self.is_change())
    }

    /// Whether there is a change in the draft, or somebody in its field.
    fn stays(&mut self) -> bool {
        // What is on its way may have come, or be from before it.
        if self.sent.is_some() || self.is_change() {
            return true;
        }
        self.refused = None;
        !self.is_left && !self.is_same()
    }

    /// The plugin has other bounds for the setting: what was not right may be,
    /// or is wrong in another way.
    fn judge_again(&mut self) {
        if self.refused.take().is_some()
            && let Err(error) = self.known.change(&self.text)
        {
            self.refuse(error.fault());
        }
    }

    fn refuse(&mut self, fault: PluginSettingFault) {
        let of = self.text.clone();
        self.refused = Some(SettingRefused { fault, of });
    }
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

    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }

    /// How many settings a save would change.
    pub fn count(&self) -> usize {
        let drafts = self.settings.values();
        drafts.filter(|drafted| drafted.is_change()).count()
    }

    /// Something else stands in the field of a setting. What was wrong with
    /// the one before goes with it. Whether it is a change is asked when the
    /// draft [meets](Self::meet) what the party has, as after every turn.
    pub fn set(&mut self, setting: &PluginSetting, text: SettingText) {
        let is_known = self.settings.contains_key(&setting.key);
        let has_room = is_known || self.settings.len() < MAX_PLUGIN_SETTINGS;
        let known = Known::of(setting, |_| None);
        let Some(known) = known.filter(|known| has_room && known.is_secret() == text.is_secret())
        else {
            return;
        };
        let before = self.settings.remove(&setting.key);
        let last = before.as_ref().map(|before| before.last);
        let drafted = Drafted {
            text,
            refused: None,
            known,
            last: last.unwrap_or(LastSave::Over),
            is_left: false,
            sent: before.and_then(|before| before.sent),
        };
        self.settings.insert(setting.key.clone(), drafted);
    }

    /// The party, or the check before it is asked, does not take what stands
    /// in this field.
    pub fn refuse(&mut self, key: &str, fault: PluginSettingFault) {
        if let Some(drafted) = self.settings.get_mut(key) {
            drafted.refuse(fault);
        }
    }

    /// The focus left the field: one that is no change shows what the party
    /// has, as the party says it.
    pub fn leave(&mut self, key: &str) {
        if let Some(drafted) = self.settings.get_mut(key) {
            drafted.is_left = true;
        }
    }

    /// The fields are not on show any more.
    pub fn leave_all(&mut self) {
        for drafted in self.settings.values_mut() {
            drafted.is_left = true;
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
                return drafted.is_change();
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
            drafted.last = LastSave::Over;
            drafted.known.takes(&sent.change);
            taken.push((key.clone(), sent.change));
            drafted.text != sent.text
        });
        taken
    }

    /// The party did not take this save, or nobody knows whether it did: all
    /// of it can be sent again. Whether the field of `key` still says what was
    /// sent, and is a change; then that is refused for `fault`.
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
            drafted.last = match about {
                Some(_) => LastSave::Over,
                None => LastSave::Lost,
            };
            let fault = about.filter(|(named, _)| named == key);
            let is_as_sent = drafted.text == sent.text && drafted.is_change();
            if let Some((_, fault)) = fault.filter(|_| is_as_sent) {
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
            true
        });
    }

    /// A list came that was asked for after every answer: what it has is what
    /// came of a save whose own answer got lost.
    pub fn list_came(&mut self) {
        for drafted in self.settings.values_mut() {
            if drafted.last == LastSave::Lost {
                drafted.last = LastSave::Listed;
            }
        }
    }

    /// The party has `now` of the plugin, and `cut` leaves the roles it has in
    /// a list of them: every draft is compared with that. A change goes with
    /// its setting, and when it is none. While a plugin is read the party does
    /// not say what its settings are: the changes stay, and their fields are
    /// not on show.
    pub fn meet(&mut self, now: &ListedPlugin, cut: impl Fn(&str) -> Option<String>) {
        for drafted in self.settings.values_mut() {
            drafted.without_roles(&cut);
        }
        if !says_its_settings(now) {
            self.leave_all();
            return;
        }
        self.settings.retain(|key, drafted| {
            let setting = find(&now.settings, key);
            let known = setting.and_then(|setting| Known::of(setting, &cut));
            known.is_some_and(|known| drafted.meets(known))
        });
    }
}
