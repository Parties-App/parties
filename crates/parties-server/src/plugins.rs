//! The plugins of a server as it keeps them, and what it says of them
//! (`docs/architecture/21-plugins.md` sections 6 and 8).
//!
//! | | Where it lives |
//! |---|---|
//! | [`InstalledPlugin`] | In the database: what those who administer the server decided |
//! | [`PluginFacts`] | In the package: what the plugin is and asks for. Read again at every start |
//!
//! What is known of a package is a [`PackageState`]: right after a start
//! nothing is, and it may be missing. No plugin runs yet: one that is on and
//! lacks nothing waits for that.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use parties_perm::ChannelId;
use parties_plugin_api::manifest::{Asked, Capability, PluginId, Setting, SettingKind};
use parties_plugin_api::{Manifest, Package};
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, PluginSettingKind, PluginState};

use crate::ids::PluginNumber;

/// Why a plugin that lacks nothing does not run.
pub const NOTHING_RUNS_YET: &str = "waits: this version of the server does not run plugins yet";

/// What the server keeps of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledPlugin {
    /// What the audit log and the database name it by. An update keeps it.
    pub number: PluginNumber,
    /// The id the manifest gives it.
    pub id: PluginId,
    /// The version that is installed.
    pub version: String,
    /// The hash of its package.
    pub sha512: [u8; CONTENT_HASH_LEN],
    /// Somebody wants it to run.
    pub enabled: bool,
    /// What the owner approved, in writing ([`Asked`]).
    pub approved: BTreeSet<String>,
    /// The channels it works in.
    pub channels: BTreeSet<ChannelId>,
    /// The settings that were given a value, by key.
    pub settings: BTreeMap<String, SettingValue>,
}

/// The value somebody gave a setting. What a secret says is in the database
/// alone, so that nothing here can print it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    /// The value in writing.
    Plain(String),
    /// There is one.
    Secret,
}

/// What a secret of a plugin says, on its way to the database or from it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(pub(crate) String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What a package says of its plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginFacts {
    /// The id of the plugin.
    pub id: PluginId,
    /// Its version.
    pub version: String,
    /// The hash of the package these facts are from.
    pub sha512: [u8; CONTENT_HASH_LEN],
    /// Name, summary and publisher, in English.
    words: [String; 3],
    /// All it asks for, in writing.
    asked: Vec<String>,
    /// It asks to hear voices or to read messages.
    overhears: bool,
    /// Its settings and their labels.
    settings: Vec<(Setting, String)>,
}

/// What the server knows of the package of a plugin that is installed.
#[derive(Clone, Copy, Debug)]
pub enum PackageState<'a> {
    /// It is there, and says this.
    Read(&'a PluginFacts),
    /// The server has just started and has not read it yet.
    Checking,
    /// It could not be read, and may be whole for all that.
    Unreadable,
    /// It is not there, or what is there is not what was installed.
    Missing,
}

/// What the packages of the installed plugins turned out to be when they were
/// read. A plugin that is not in here has none.
#[derive(Debug, Default)]
pub struct Packages {
    /// What the ones say that are what was installed.
    pub read: Vec<PluginFacts>,
    /// The plugins whose package could not be read.
    pub unreadable: BTreeSet<PluginId>,
}

impl<'a> PackageState<'a> {
    /// What the package says.
    #[must_use]
    pub const fn facts(self) -> Option<&'a PluginFacts> {
        match self {
            Self::Read(facts) => Some(facts),
            Self::Checking | Self::Unreadable | Self::Missing => None,
        }
    }
}

impl PluginFacts {
    /// What `package`, a file with this hash, says.
    #[must_use]
    pub fn of(package: &Package, sha512: [u8; CONTENT_HASH_LEN]) -> Self {
        let Manifest {
            face,
            capabilities,
            settings,
            ..
        } = package.manifest();
        let about = &face.plugin;
        let english = |key: &str| package.english(key).unwrap_or_default().to_owned();
        Self {
            id: about.id.clone(),
            version: about.version.to_string(),
            sha512,
            words: [
                english(&about.name),
                english(&about.summary),
                about.publisher.clone(),
            ],
            asked: capabilities.asked().iter().map(Asked::to_string).collect(),
            overhears: [Capability::VoiceListen, Capability::ChatRead]
                .into_iter()
                .any(|capability| capabilities.has(capability)),
            settings: settings
                .iter()
                .map(|setting| (setting.clone(), english(&setting.label)))
                .collect(),
        }
    }

    /// All it asks for, in writing.
    #[must_use]
    pub fn asked(&self) -> &[String] {
        &self.asked
    }

    /// Whether it asks to hear voices or to read messages: then only the
    /// owner says in which channels.
    #[must_use]
    pub const fn overhears(&self) -> bool {
        self.overhears
    }

    /// One of its settings.
    #[must_use]
    pub fn setting(&self, key: &str) -> Option<&Setting> {
        let mut settings = self.settings.iter().map(|(setting, _)| setting);
        settings.find(|setting| setting.key == key)
    }

    /// Whether a value a setting was given holds in this version too: the
    /// setting is still there and takes such a value.
    pub(crate) fn still_holds(&self, key: &str, value: &SettingValue) -> bool {
        let kind = self.setting(key).map(|setting| &setting.kind);
        match (kind, value) {
            (Some(SettingKind::Secret { .. }), SettingValue::Secret) => true,
            (Some(SettingKind::Secret { .. }) | None, _) | (_, SettingValue::Secret) => false,
            (Some(kind), SettingValue::Plain(value)) => kind.read(value).as_ref() == Ok(value),
        }
    }
}

impl InstalledPlugin {
    /// What it asks for and the owner has not approved.
    #[must_use]
    pub fn unapproved(&self, facts: &PluginFacts) -> Vec<String> {
        let asked = facts.asked.iter();
        asked
            .filter(|asked| !self.approved.contains(*asked))
            .cloned()
            .collect()
    }

    /// What it does or waits for, and that in words.
    #[must_use]
    pub fn state(&self, package: PackageState<'_>) -> (PluginState, String) {
        let facts = match package {
            PackageState::Read(facts) => facts,
            PackageState::Checking => {
                let reason = "the server has just started and is reading its package";
                return (PluginState::Checking, reason.to_owned());
            }
            PackageState::Unreadable => {
                let reason = "its package cannot be read, and the log of the server says why: \
                              start the server again, or install the plugin again";
                return (PluginState::Unreadable, reason.to_owned());
            }
            PackageState::Missing => {
                let reason = "Install it again: its package is missing or damaged";
                return (PluginState::InstallAgain, reason.to_owned());
            }
        };
        if !self.unapproved(facts).is_empty() {
            let reason = "waits: the owner has not approved all it asks for";
            return (PluginState::NeedsApproval, reason.to_owned());
        }
        if !self.enabled {
            return (PluginState::Off, "is off".to_owned());
        }
        let lacking = facts.settings.iter().find(|(setting, _)| {
            setting.required
                && setting.kind.default_value().is_none()
                && !self.settings.contains_key(&setting.key)
        });
        if let Some((setting, _)) = lacking {
            let reason = format!("waits: the setting {} needs a value", setting.key);
            return (PluginState::NeedsSettings, reason);
        }
        (PluginState::Waiting, NOTHING_RUNS_YET.to_owned())
    }

    /// The plugin as `ListPlugins` has it, for somebody who sees these
    /// channels.
    pub(crate) fn listed(
        &self,
        package: PackageState<'_>,
        sees: impl Fn(ChannelId) -> bool,
    ) -> ListedPlugin {
        let (state, reason) = self.state(package);
        let facts = package.facts();
        let [name, summary, publisher] = facts.map(|facts| facts.words.clone()).unwrap_or_default();
        let channels = self.channels.iter().filter(|channel| sees(**channel));
        let info = v2::PluginInfo {
            id: self.id.to_string(),
            version: self.version.clone(),
            name,
            summary,
            publisher,
            enabled: self.enabled,
            state: state.into(),
            reason,
            capabilities: facts.map(|facts| facts.asked.clone()).unwrap_or_default(),
            unapproved: facts
                .map(|facts| self.unapproved(facts))
                .unwrap_or_default(),
            channel_ids: channels.map(|channel| channel.0).collect(),
        };
        let settings = facts.map_or(&[][..], |facts| &facts.settings).iter();
        ListedPlugin {
            info,
            settings: settings
                .map(|(setting, label)| {
                    wire_setting(setting, label, self.settings.get(&setting.key))
                })
                .collect(),
        }
    }
}

fn wire_setting(setting: &Setting, label: &str, given: Option<&SettingValue>) -> v2::PluginSetting {
    let value = match given {
        Some(SettingValue::Plain(value)) => value.clone(),
        Some(SettingValue::Secret) => String::new(),
        None => setting.kind.default_value().unwrap_or_default(),
    };
    let wire = v2::PluginSetting {
        key: setting.key.clone(),
        label: label.to_owned(),
        required: setting.required,
        is_set: given.is_some(),
        value,
        ..v2::PluginSetting::default()
    };
    match &setting.kind {
        SettingKind::Text { most, .. } => v2::PluginSetting {
            kind: PluginSettingKind::Text.into(),
            most_chars: *most,
            ..wire
        },
        SettingKind::Secret { most } => v2::PluginSetting {
            kind: PluginSettingKind::Secret.into(),
            most_chars: *most,
            ..wire
        },
        SettingKind::Number {
            least, most, step, ..
        } => v2::PluginSetting {
            kind: PluginSettingKind::Number.into(),
            least: *least,
            most: *most,
            step: step.unwrap_or(0.0),
            ..wire
        },
        SettingKind::Toggle { .. } => v2::PluginSetting {
            kind: PluginSettingKind::Toggle.into(),
            ..wire
        },
        SettingKind::Choice { choices, .. } => v2::PluginSetting {
            kind: PluginSettingKind::Choice.into(),
            choices: choices.iter().map(|choice| choice.value.clone()).collect(),
            ..wire
        },
        SettingKind::Roles => v2::PluginSetting {
            kind: PluginSettingKind::Roles.into(),
            ..wire
        },
    }
}

#[cfg(test)]
mod tests;
