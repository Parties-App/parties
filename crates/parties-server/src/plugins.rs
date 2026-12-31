//! The plugins of a server as it keeps them, and what it says of them
//! (`docs/architecture/21-plugins.md` sections 6 and 8).
//!
//! | | Where it lives |
//! |---|---|
//! | [`InstalledPlugin`] | In the database: what those who administer the server decided |
//! | [`PluginFacts`] | In the package: what the plugin is and asks for. Read again at every start |
//!
//! What is known of a package is a [`PackageState`]: right after a start
//! nothing is, and it may be missing. A plugin that is on and lacks nothing is
//! wanted, and does what the [`RunState`] of its run says.

mod activities;
mod clock;
mod pages;
mod runs;

use core::fmt;
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};

use parties_perm::{ChannelId, Timestamp};
use parties_plugin_api::manifest::{
    Asked, Capability, FaceManifest, Opens, PluginId, Setting, SettingKind,
};
use parties_plugin_api::{Manifest, Package, Part, Parts};
use parties_plugin_host::Usage;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, PluginOpens, PluginSettingKind, PluginState};

use crate::ids::PluginNumber;
use crate::model::ChannelKind;

use self::activities::ActivityRules;

pub use self::activities::KeptActivity;
pub use self::clock::PartyClock;
pub use self::pages::{PageEar, PageNews};
pub use self::runs::{
    Ear, Gauge, News, OffBecause, PluginRuns, Removal, RunId, RunState, WantedRun,
};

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
    /// Why the server turned it off, if it did.
    pub off_because: Option<OffBecause>,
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

/// Who wrote a message of a plugin: kept with the message, so that it reads the
/// same when the plugin is gone or has another name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAuthor {
    /// The id of the plugin.
    pub plugin: PluginId,
    /// The name it had, made to fit where the names of members stand.
    pub name: String,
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
    /// Name, summary, publisher and notice, in English.
    words: [String; 4],
    /// All it asks for, in writing.
    asked: Vec<String>,
    /// It asks to hear voices or to read messages.
    overhears: bool,
    plays_sound: bool,
    /// Where its activities run, if it has any.
    activity: Option<ActivityRules>,
    /// Its settings, each with its label and its hint in English.
    settings: Vec<(Setting, [String; 2])>,
    /// What the clients are told of it while it runs.
    wire: v2::Plugin,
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
    /// The plugins the server was preparing when it ended.
    pub ended_preparing: BTreeSet<PluginId>,
    /// The server ended again and again while plugins ran.
    pub ended_often: bool,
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
        let maybe = |key: &Option<String>| key.as_deref().map(english).unwrap_or_default();
        Self {
            wire: wire_plugin(face, package.parts()),
            id: about.id.clone(),
            version: about.version.to_string(),
            sha512,
            words: [
                english(&about.name),
                english(&about.summary),
                about.publisher.clone(),
                maybe(&about.notice),
            ],
            asked: capabilities.asked().iter().map(Asked::to_string).collect(),
            overhears: [Capability::VoiceListen, Capability::ChatRead]
                .into_iter()
                .any(|capability| capabilities.has(capability)),
            plays_sound: capabilities.has(Capability::VoicePlay),
            activity: face.activity.as_ref().map(ActivityRules::from),
            settings: settings
                .iter()
                .map(|setting| {
                    let words = [english(&setting.label), maybe(&setting.hint)];
                    (setting.clone(), words)
                })
                .collect(),
        }
    }

    /// Its name, in English.
    pub(crate) fn name(&self) -> &str {
        &self.words[0]
    }

    /// The plugin for the clients.
    #[must_use]
    pub const fn wire(&self) -> &v2::Plugin {
        &self.wire
    }

    /// How long the part with this hash is, if it has such a part.
    pub(crate) fn part_len(&self, sha512: &[u8; CONTENT_HASH_LEN]) -> Option<u64> {
        let v2::Plugin {
            face, assets, code, ..
        } = &self.wire;
        let mut parts = [face, assets, code].into_iter().flatten();
        let part = parts.find(|part| part.sha512[..] == sha512[..]);
        part.map(|part| part.size)
    }

    /// Whether it asks to play sound in the voice channels.
    pub(crate) const fn plays_sound(&self) -> bool {
        self.plays_sound
    }

    /// How many of its activities can run at a time in a channel of this
    /// kind.
    pub(crate) fn activities_in(&self, kind: ChannelKind) -> usize {
        let rules = self.activity.as_ref();
        rules.map_or(0, |rules| rules.most_in(kind))
    }

    /// Whether it has a command of this name.
    pub(crate) fn has_command(&self, name: &str) -> bool {
        self.wire.commands.iter().any(|command| command == name)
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

    /// Whether it is to run: it is on and lacks nothing.
    pub(crate) fn is_wanted(&self, package: PackageState<'_>) -> bool {
        self.lacking(package).is_none()
    }

    /// Why it is not to run, as a state and in words. `None`: it is.
    pub(crate) fn lacking(&self, package: PackageState<'_>) -> Option<(PluginState, String)> {
        let facts = match package {
            PackageState::Read(facts) => facts,
            PackageState::Checking => {
                let reason = "the server has just started and is reading its package";
                return Some((PluginState::Checking, reason.to_owned()));
            }
            PackageState::Unreadable => {
                let reason = "its package cannot be read, and the log of the server says why: \
                              start the server again, or install the plugin again";
                return Some((PluginState::Unreadable, reason.to_owned()));
            }
            PackageState::Missing => {
                let reason = "Install it again: its package is missing or damaged";
                return Some((PluginState::InstallAgain, reason.to_owned()));
            }
        };
        if !self.unapproved(facts).is_empty() {
            let reason = "waits: the owner has not approved all it asks for";
            return Some((PluginState::NeedsApproval, reason.to_owned()));
        }
        if !self.enabled {
            let reason = self.off_because.map_or("is off", OffBecause::words);
            return Some((PluginState::Off, reason.to_owned()));
        }
        let lacking = facts.settings.iter().find(|(setting, _)| {
            setting.required
                && setting.kind.default_value().is_none()
                && !self.settings.contains_key(&setting.key)
        });
        lacking.map(|(setting, _)| {
            let reason = format!("waits: the setting {} needs a value", setting.key);
            (PluginState::NeedsSettings, reason)
        })
    }

    /// The plugin as `ListPlugins` has it at the moment `now`, for somebody who
    /// sees these channels. `run` is what became of its run, if it is wanted.
    pub(crate) fn listed(
        &self,
        package: PackageState<'_>,
        run: Option<&RunState>,
        now: Timestamp,
        sees: impl Fn(ChannelId) -> bool,
    ) -> ListedPlugin {
        let (mut usage, mut retry_in_ms) = (None, 0);
        let (state, reason) = match (self.lacking(package), run) {
            (Some(lacking), _) => lacking,
            (None, None | Some(RunState::Preparing)) => {
                (PluginState::Preparing, "is being prepared".to_owned())
            }
            (None, Some(RunState::Running { gauge, .. })) => {
                usage = Some(wire_usage(gauge.read()));
                (PluginState::Running, "runs".to_owned())
            }
            (None, Some(RunState::Failed { reason, retry_at })) => {
                // 0 is for one that is not started again.
                let left = retry_at.map(|at| at.0.saturating_sub(now.0).max(1));
                retry_in_ms = left.unwrap_or(0);
                (PluginState::Failed, reason.clone())
            }
        };
        let facts = package.facts();
        let [name, summary, publisher, notice] =
            facts.map(|facts| facts.words.clone()).unwrap_or_default();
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
            usage,
            retry_in_ms,
            notice,
        };
        let settings = facts.map_or(&[][..], |facts| &facts.settings).iter();
        ListedPlugin {
            info,
            settings: settings
                .map(|(setting, words)| {
                    wire_setting(setting, words, self.settings.get(&setting.key))
                })
                .collect(),
        }
    }
}

fn wire_plugin(face: &FaceManifest, parts: &Parts) -> v2::Plugin {
    let part = |part: &Part| v2::PluginPart {
        sha512: part.sha512().to_vec().into(),
        size: part.bytes().len() as u64,
    };
    let opens = match face.activity.as_ref().map(|activity| activity.opens) {
        None => PluginOpens::Unspecified,
        Some(Opens::Page) => PluginOpens::Page,
        Some(Opens::Nothing) => PluginOpens::Nothing,
    };
    v2::Plugin {
        id: face.plugin.id.to_string(),
        version: face.plugin.version.to_string(),
        opens: opens.into(),
        face: Some(part(&parts.face)),
        assets: parts.assets.as_ref().map(part),
        code: parts.code.as_ref().map(part),
        commands: face.commands.iter().map(|one| one.name.clone()).collect(),
    }
}

fn wire_usage(usage: Usage) -> v2::PluginUsage {
    let ms = |time: Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
    v2::PluginUsage {
        memory: usage.memory,
        memory_limit: usage.memory_limit,
        disk: usage.disk,
        disk_limit: usage.disk_limit,
        processor_ms: ms(usage.processor),
        running_ms: ms(usage.running),
    }
}

fn wire_setting(
    setting: &Setting,
    [label, hint]: &[String; 2],
    given: Option<&SettingValue>,
) -> v2::PluginSetting {
    let value = match given {
        Some(SettingValue::Plain(value)) => value.clone(),
        Some(SettingValue::Secret) => String::new(),
        None => setting.kind.default_value().unwrap_or_default(),
    };
    let wire = v2::PluginSetting {
        key: setting.key.clone(),
        label: label.clone(),
        hint: hint.clone(),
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
