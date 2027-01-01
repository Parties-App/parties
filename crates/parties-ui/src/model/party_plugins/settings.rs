//! The settings of the plugin on show: what the party has of each, what stands
//! in its field, and what a save would send of it.
//!
//! What is right is said by the check the server makes as well
//! ([`SettingKind::read`]), and by nothing else.

use core::fmt;
use core::ops::Deref;

use parties_plugin_api::limits::MAX_SETTING_ROLES;
use parties_plugin_api::manifest::{Choice, SettingKind, ValueError};
use parties_proto::plugins::fits_a_request;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{ConfigurePlugin, PluginSecret, PluginSettingChange, PluginSettingFault};
use zeroize::Zeroizing;

use crate::model::{ListField, OpenList, PartyId, Role};
use crate::msg;

/// A setting, by its plugin and its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingName {
    pub plugin: String,
    pub key: String,
}

/// What stands in the field of a setting, as it would be written to the party.
/// It is wiped when it is dropped, and `Debug` says nothing of a secret.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SettingText {
    text: Zeroizing<String>,
    is_secret: bool,
}

impl SettingText {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: Zeroizing::new(text.into()),
            is_secret: false,
        }
    }

    pub fn secret(text: impl Into<String>) -> Self {
        Self {
            is_secret: true,
            ..Self::plain(text)
        }
    }

    pub const fn is_secret(&self) -> bool {
        self.is_secret
    }
}

impl Deref for SettingText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for SettingText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_secret {
            f.debug_struct("SettingText").finish_non_exhaustive()
        } else {
            fmt::Debug::fmt(&**self, f)
        }
    }
}

/// What a save sends of a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingChange {
    /// It goes back to what the plugin has for it.
    Default,
    /// As the party keeps it.
    Value(SettingText),
}

impl SettingChange {
    fn to_wire(&self) -> Option<Value> {
        let Self::Value(text) = self else {
            return None;
        };
        let value = text.to_string();
        Some(if text.is_secret() {
            Value::Secret(PluginSecret { value })
        } else {
            Value::Text(value)
        })
    }
}

/// What a save has to send of a setting of this kind, in whose field `text`
/// stands: nothing where the party would keep what it has, and nothing for a
/// secret without a text. The party has `saved` for it, which is the plugin's
/// own unless it `is_set`; of a secret that is always empty.
///
/// # Errors
///
/// A [`ValueError`]: the party would not take it.
pub fn setting_change(
    kind: &SettingKind,
    (saved, is_set): (&str, bool),
    text: &SettingText,
) -> Result<Option<SettingChange>, ValueError> {
    if **text == *saved {
        return Ok(None);
    }
    // The plugin's own is there already where nobody gave it another.
    let default = || is_set.then_some(SettingChange::Default);
    if text.is_empty() {
        return Ok(default());
    }
    let kept = kind.read(text)?;
    Ok(if text.is_secret() {
        Some(SettingChange::Value(SettingText::secret(kept)))
    } else if kept == saved {
        None
    } else if kept.is_empty() {
        default()
    } else {
        Some(SettingChange::Value(SettingText::plain(kept)))
    })
}

/// Why a value is not taken, by this window or by the party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingRefused {
    pub fault: PluginSettingFault,
    /// The value it is about.
    pub of: SettingText,
}

/// A setting, as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingRow {
    pub key: String,
    /// What the plugin calls it.
    pub label: String,
    /// What it says more, with the bounds of a number behind it.
    pub hint: String,
    /// What a value of it may be. The labels of choices are as they are shown.
    pub kind: SettingKind,
    /// The value the party has, or the one of the plugin. Of a secret it is
    /// always empty. Without the roles that are gone.
    pub saved: String,
    /// The party has a value for it.
    pub is_set: bool,
    /// The plugin cannot start without it, and it has none.
    pub is_missing: bool,
    /// What stands in the field.
    pub text: SettingText,
    /// A secret that is there is to be replaced: its field is open.
    pub is_replaced: bool,
    /// The roles that are chosen.
    pub roles: Vec<Role>,
    /// The value of the party names a role that is gone.
    pub role_gone: bool,
    pub refused: Option<SettingRefused>,
}

impl SettingRow {
    /// Whether its value is typed into a field.
    pub const fn is_typed(&self) -> bool {
        matches!(
            self.kind,
            SettingKind::Text { .. } | SettingKind::Number { .. } | SettingKind::Secret { .. }
        )
    }

    /// The same with another text in its field.
    pub fn with_text(mut self, text: &str) -> Self {
        self.text = if self.text.is_secret() {
            SettingText::secret(text)
        } else {
            SettingText::plain(text)
        };
        self
    }

    /// What a save has to send of it.
    ///
    /// # Errors
    ///
    /// A [`ValueError`]: the party would not take it.
    pub fn change(&self) -> Result<Option<SettingChange>, ValueError> {
        setting_change(&self.kind, (&self.saved, self.is_set), &self.text)
    }

    /// What is wrong with what stands there. It belongs to the value it was
    /// said of: another one in the field is another matter. Roles change
    /// without the user as well, when one is deleted, and then it still says
    /// why nothing was saved.
    fn fault(&self) -> Option<PluginSettingFault> {
        let refused = self.refused.as_ref()?;
        let stands = refused.of == self.text || self.kind == SettingKind::Roles;
        stands.then_some(refused.fault)
    }

    /// Whether what stands there is known not to be taken.
    pub fn is_wrong(&self) -> bool {
        let refused = self.refused.as_ref();
        refused.is_some_and(|refused| refused.of == self.text)
    }

    /// The same in words, for under the field.
    pub fn fault_text(&self) -> Option<String> {
        Some(fault_text(self.fault()?, &self.kind))
    }

    /// What there is to choose from.
    pub fn choices(&self) -> &[Choice] {
        match &self.kind {
            SettingKind::Choice { choices, .. } => choices,
            _ => &[],
        }
    }

    /// The choice that is in use, by its place. `None` when there is none.
    fn chosen(&self) -> Option<usize> {
        let mut choices = self.choices().iter();
        choices.position(|choice| choice.value == *self.text)
    }

    /// The same, as it is shown. Empty when there is none.
    pub fn choice(&self) -> &str {
        let chosen = self.chosen();
        chosen.map_or("", |place| &self.choices()[place].label)
    }
}

/// What the words under a field say.
fn fault_text(fault: PluginSettingFault, kind: &SettingKind) -> String {
    match (fault, kind) {
        (
            PluginSettingFault::TooLong,
            SettingKind::Text { most, .. } | SettingKind::Secret { most },
        ) => msg::plugins_setting_too_long(*most),
        (PluginSettingFault::NotALine, _) => msg::plugins_setting_one_line().to_owned(),
        (PluginSettingFault::NotANumber, _) => msg::plugins_setting_number().to_owned(),
        (PluginSettingFault::OutOfRange, SettingKind::Number { least, most, .. }) => {
            range(*least, *most)
        }
        (PluginSettingFault::NotAStep, kind @ SettingKind::Number { .. }) => bounds(kind),
        (PluginSettingFault::NotAValue, _) => msg::plugins_setting_choose().to_owned(),
        (PluginSettingFault::TooManyRoles, _) => msg::plugins_setting_roles(MAX_SETTING_ROLES),
        (PluginSettingFault::NoSuchRole, _) => msg::plugins_setting_no_role().to_owned(),
        // One this version does not know, or one that does not go with the
        // setting.
        _ => msg::error_value().to_owned(),
    }
}

/// What a number may be, in words. Empty for the other kinds.
pub fn bounds(kind: &SettingKind) -> String {
    match kind {
        SettingKind::Number {
            least,
            most,
            step: Some(step),
            ..
        } => msg::plugins_setting_step(&shown(*least), &shown(least + step), &shown(*most)),
        SettingKind::Number { least, most, .. } => range(*least, *most),
        _ => String::new(),
    }
}

fn range(least: f64, most: f64) -> String {
    msg::plugins_setting_range(&shown(least), &shown(most))
}

/// A number in a sentence: without what binary fractions leave behind it, and
/// with an exponent where it would be a row of zeros.
fn shown(number: f64) -> String {
    let short: f64 = format!("{:.14e}", number + 0.0).parse().unwrap_or(number);
    let size = short.abs();
    if size >= 1e15 || (size > 0.0 && size < 1e-6) {
        format!("{short:e}")
    } else {
        short.to_string()
    }
}

/// Where the keyboard is to go: to the field of a setting, once for each
/// number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingFocus {
    pub number: u64,
    pub key: String,
}

/// The settings of the plugin on show.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginSettings {
    /// The party they are in: two parties can have the same plugin.
    pub party: PartyId,
    pub plugin: String,
    /// What it is called.
    pub name: String,
    /// In the order of the plugin.
    pub rows: Vec<SettingRow>,
    /// How many changes wait while the party does not say what the settings
    /// are: it reads the plugin.
    pub waiting: usize,
    /// Nothing can be changed or saved, as the plugin stands.
    pub rests: bool,
    /// A save is on its way.
    pub saving: bool,
    pub focus: Option<SettingFocus>,
    /// The key of the setting whose list of choices is open.
    pub choosing: Option<String>,
}

/// What the bar under the page says of the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsUnsaved {
    /// This would be saved.
    Change(String),
    /// This keeps a save back.
    Problem(&'static str),
}

impl PluginSettings {
    pub fn row(&self, key: &str) -> Option<&SettingRow> {
        self.rows.iter().find(|row| row.key == key)
    }

    /// The list of the choices of a setting, while it is open.
    pub fn open_list(&self) -> Option<OpenList> {
        let row = self.row(self.choosing.as_ref()?)?;
        let labels = row.choices().iter().map(|choice| choice.label.clone());
        let (labels, chosen) = (labels.collect(), row.chosen());
        Some(OpenList::of_choices(
            ListField::PluginSetting,
            labels,
            chosen,
        ))
    }

    /// What is changed and not saved, if anything is.
    pub fn unsaved(&self) -> Option<SettingsUnsaved> {
        if self.rows.iter().any(SettingRow::is_wrong) {
            return Some(SettingsUnsaved::Problem(msg::plugins_setting_wrong()));
        }
        let changed = |row: &&SettingRow| !matches!(row.change(), Ok(None));
        let mut changed = self.rows.iter().filter(changed);
        let line = match (changed.next(), changed.count() + self.waiting) {
            (None, 0) => return None,
            (Some(only), 0) => msg::plugins_settings_change(&only.label, &self.name),
            (None, count) => msg::plugins_settings_changes(count, &self.name),
            (Some(_), others) => msg::plugins_settings_changes(others + 1, &self.name),
        };
        Some(if fits_a_request(self.request()) {
            SettingsUnsaved::Change(line)
        } else {
            SettingsUnsaved::Problem(msg::plugins_settings_too_much())
        })
    }

    /// Everything that is changed, in one request. What the party would not
    /// take is in it as it stands.
    pub fn request(&self) -> ConfigurePlugin {
        let changes = self.rows.iter().filter_map(|row| {
            let change = match row.change() {
                Ok(change) => change?,
                Err(_) => SettingChange::Value(row.text.clone()),
            };
            Some(PluginSettingChange {
                key: row.key.clone(),
                value: change.to_wire(),
            })
        });
        ConfigurePlugin {
            plugin_id: self.plugin.clone(),
            changes: changes.collect(),
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
