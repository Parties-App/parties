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
mod included;
mod listing;
mod pages;
mod runs;

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use parties_identity::Zeroizing;

use parties_perm::ChannelId;
use parties_plugin_api::manifest::{
    Capability, FaceManifest, Opens, PluginId, Setting, SettingKind,
};
use parties_plugin_api::{NamedTexts, Package, Part, Parts};
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::v2::{self, PluginCause, PluginOpens, PluginState};

use crate::ids::PluginNumber;
use crate::model::ChannelKind;

use self::activities::ActivityRules;

pub use self::activities::KeptActivity;
pub use self::clock::PartyClock;
pub use self::included::IncludedPlugin;
pub(crate) use self::listing::Viewer;
pub use self::pages::{PageEar, PageNews};
pub use self::runs::{
    Ear, FailedBecause, Gauge, News, OffBecause, PluginRuns, Removal, RunId, RunState, WantedRun,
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
    /// What the owner approved, in writing
    /// ([`Asked`](parties_plugin_api::manifest::Asked)).
    pub approved: BTreeSet<String>,
    /// There was a version of which everything it asked for was approved: what
    /// is not approved now is new.
    pub was_approved: bool,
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

/// What a secret of a plugin says, on its way to the database or from it. Its
/// memory is wiped afterwards.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(Zeroizing<String>);

impl Secret {
    pub(crate) fn new(says: String) -> Self {
        Self(Zeroizing::new(says))
    }

    pub(crate) fn says(&self) -> &str {
        &self.0
    }
}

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
    /// Its texts, and the keys of its name, its summary and its notice.
    texts: Arc<NamedTexts>,
    name: String,
    summary: String,
    notice: Option<String>,
    publisher: String,
    /// All it asks for, and the same in writing.
    abilities: Vec<v2::PluginAbility>,
    asked: Vec<String>,
    /// It asks to hear voices or to read messages.
    overhears: bool,
    /// Where its activities run, if it has any.
    activity: Option<ActivityRules>,
    settings: Vec<Setting>,
    /// What the clients are told of it while it runs, but for the channels.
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

/// Why a plugin is not to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lacking {
    pub state: PluginState,
    /// Where the state alone does not say it.
    pub cause: PluginCause,
    /// The same in words.
    pub reason: String,
}

impl Lacking {
    fn new(state: PluginState, reason: impl Into<String>) -> Self {
        Self {
            state,
            cause: PluginCause::Unspecified,
            reason: reason.into(),
        }
    }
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
        let manifest = package.manifest();
        let face = &manifest.face;
        let about = &face.plugin;
        let has = |capability| manifest.capabilities.has(capability);
        let abilities = manifest.abilities();
        let asked = abilities.iter().map(|one| one.capability.clone());
        Self {
            wire: wire_plugin(face, package.parts(), has(Capability::VoicePlay)),
            id: about.id.clone(),
            version: about.version.to_string(),
            sha512,
            texts: Arc::new(package.texts().clone()),
            name: about.name.clone(),
            summary: about.summary.clone(),
            notice: about.notice.clone(),
            publisher: about.publisher.clone(),
            asked: asked.collect(),
            abilities,
            overhears: has(Capability::VoiceListen) || has(Capability::ChatRead),
            activity: face.activity.as_ref().map(ActivityRules::from),
            settings: manifest.settings.clone(),
        }
    }

    /// The text behind a key of the manifest, which every package has in
    /// English.
    fn say(&self, language: &str, key: &str) -> String {
        let text = self.texts.say(language, key);
        text.unwrap_or_default().to_owned()
    }

    /// Its name, in English: what is written in the chat stands there for
    /// everybody.
    pub(crate) fn name(&self) -> String {
        self.say("", &self.name)
    }

    /// The plugin for the clients, without the channels it works in.
    #[must_use]
    pub const fn wire(&self) -> &v2::Plugin {
        &self.wire
    }

    /// The same for clients that see these of the channels it works in.
    #[must_use]
    pub(crate) fn wire_in(&self, channel_ids: Vec<u64>) -> v2::Plugin {
        v2::Plugin {
            channel_ids,
            ..self.wire.clone()
        }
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
        self.wire.plays_sound
    }

    /// How many of its activities can run at a time in a channel of this
    /// kind.
    pub(crate) fn activities_in(&self, kind: ChannelKind) -> usize {
        let rules = self.activity.as_ref();
        rules.map_or(0, |rules| rules.most_in(kind))
    }

    /// The kinds of channels it can work in. A plugin without an activity
    /// answers commands and writes, which goes in all.
    pub(crate) fn channel_kinds(&self) -> impl Iterator<Item = ChannelKind> {
        let kinds = [ChannelKind::Voice, ChannelKind::Text].into_iter();
        kinds.filter(|kind| self.activity.is_none() || self.activities_in(*kind) > 0)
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
        self.settings.iter().find(|setting| setting.key == key)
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

    /// The plugin has another package, or the owner approved something: keeps
    /// in mind that nothing is left to approve, if that is so.
    pub(crate) fn note_approval(&mut self, facts: &PluginFacts) {
        self.was_approved |= self.unapproved(facts).is_empty();
    }

    /// Whether it is to run: it is on and lacks nothing.
    pub(crate) fn is_wanted(&self, package: PackageState<'_>) -> bool {
        self.lacking(package).is_none()
    }

    /// Why it is not to run. `None`: it is.
    pub(crate) fn lacking(&self, package: PackageState<'_>) -> Option<Lacking> {
        let facts = match package {
            PackageState::Read(facts) => facts,
            PackageState::Checking => {
                let reason = "the server has just started and is reading its package";
                return Some(Lacking::new(PluginState::Checking, reason));
            }
            PackageState::Unreadable => {
                let reason = "its package cannot be read, and the log of the server says why: \
                              start the server again, or install the plugin again";
                return Some(Lacking::new(PluginState::Unreadable, reason));
            }
            PackageState::Missing => {
                let reason = "Install it again: its package is missing or damaged";
                return Some(Lacking::new(PluginState::InstallAgain, reason));
            }
        };
        if !self.unapproved(facts).is_empty() {
            let reason = "waits: the owner has not approved all it asks for";
            return Some(Lacking::new(PluginState::NeedsApproval, reason));
        }
        if !self.enabled {
            let reason = self.off_because.map_or("is off", OffBecause::words);
            let cause = self.off_because;
            return Some(Lacking {
                cause: cause.map_or(PluginCause::TurnedOff, OffBecause::cause),
                ..Lacking::new(PluginState::Off, reason)
            });
        }
        let lacking = facts
            .settings
            .iter()
            .find(|setting| self.waits_for(setting));
        lacking.map(|setting| {
            let reason = format!("waits: the setting {} needs a value", setting.key);
            Lacking::new(PluginState::NeedsSettings, reason)
        })
    }

    /// Whether it does not run before this setting has a value.
    fn waits_for(&self, setting: &Setting) -> bool {
        setting.required
            && setting.kind.default_value().is_none()
            && !self.settings.contains_key(&setting.key)
    }
}

fn wire_plugin(face: &FaceManifest, parts: &Parts, plays_sound: bool) -> v2::Plugin {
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
        channel_ids: Vec::new(),
        plays_sound,
    }
}

#[cfg(test)]
mod tests;
