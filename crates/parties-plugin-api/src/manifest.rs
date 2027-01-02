//! `plugin.toml`: what a plugin says about itself (section 3).

mod ability;
mod asked;
mod depth;
mod listed;
mod section;
mod setting;
mod value;
mod write;

use std::collections::HashSet;

use parties_proto::plugins::is_device;
use parties_proto::text;
use semver::Version;
use toml::{Table, Value};

use crate::limits::{
    DEFAULT_CONNECTIONS, DEFAULT_DISK_MB, DEFAULT_MEMORY_MB, DEFAULT_PROCESSOR_PERCENT, ID_PARTS,
    MAX_ACTIVITIES, MAX_COMMAND_LEN, MAX_COMMANDS, MAX_CONNECTIONS, MAX_DISK_MB, MAX_ID_LEN,
    MAX_MANIFEST_LEN, MAX_MEMORY_MB, MAX_NETWORK_RULES, MAX_PROCESSOR_PERCENT, MAX_SETTINGS,
    MAX_TEXT_KEY_LEN, MAX_VERSION_LEN,
};
use crate::texts::Named;
use crate::{ApiVersion, NetworkRule};

use section::Section;

pub use asked::Asked;
pub use section::{Fault, ManifestError};
pub use setting::{Choice, Setting, SettingKind};
pub use value::ValueError;

/// `plugin.toml`, read and checked. Every text in it is a key of the files in
/// `l10n/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// `[plugin]`, `[activity]` and `[[command]]`: what the clients get, too.
    pub face: FaceManifest,
    /// `[capabilities]`
    pub capabilities: Capabilities,
    /// `[limits]`
    pub limits: Limits,
    /// `[[setting]]`
    pub settings: Vec<Setting>,
}

/// The part of the manifest that is in the face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceManifest {
    /// `[plugin]`
    pub plugin: About,
    /// `[activity]`; none for a plugin of commands and messages only.
    pub activity: Option<Activity>,
    /// `[[command]]`
    pub commands: Vec<Command>,
}

/// `[plugin]`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// Names the plugin, its folder and its settings.
    pub id: PluginId,
    /// The version of the plugin.
    pub version: Version,
    /// The version of the interface it was built against.
    pub api: ApiVersion,
    /// The key of its name.
    pub name: String,
    /// The key of what it does.
    pub summary: String,
    /// Who made it, as they call themselves.
    pub publisher: String,
    /// The key of what whoever sets it up has to know, such as the terms of a
    /// service it uses.
    pub notice: Option<String>,
}

/// The id of a plugin: a reversed domain name such as `app.parties.music`. It
/// is safe as the name of a folder on every system.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginId(String);

impl PluginId {
    /// Reads an id: two to eight parts of `a-z0-9-`, 64 characters at most.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let parts = text.split('.');
        let first = parts.clone().next().unwrap_or_default();
        let allowed = text.len() <= MAX_ID_LEN
            && ID_PARTS.contains(&parts.clone().count())
            && parts.clone().all(is_word)
            && !is_device(first);
        allowed.then(|| Self(text.to_owned()))
    }

    /// The id as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Display for PluginId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// `[activity]`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// The kinds of channels it can run in.
    pub channels: Vec<ChannelKind>,
    /// How many can run at a time in one channel.
    pub per_channel: u32,
    /// What a press on it does.
    pub opens: Opens,
}

/// A kind of channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelKind {
    /// `voice`
    Voice,
    /// `text`
    Text,
}

/// What a press on an activity does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    /// `page`: it opens the page of the client part.
    Page,
    /// `nothing`: the plugin has no client part.
    Nothing,
}

/// `[capabilities]`: what the owner is asked for when the plugin is
/// installed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Where the server part may connect to.
    pub network: Vec<NetworkRule>,
    /// Sound into the voice channel of an activity.
    pub voice_play: bool,
    /// Hearing what is said there.
    pub voice_listen: bool,
    /// Writing messages in the name of the plugin.
    pub chat_post: bool,
    /// Reading messages.
    pub chat_read: bool,
    /// It has a `[[command]]`.
    pub commands: bool,
}

/// One capability but the network, which is a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    /// `voice-play`
    VoicePlay,
    /// `voice-listen`
    VoiceListen,
    /// `chat-post`
    ChatPost,
    /// `chat-read`
    ChatRead,
    /// A `[[command]]`
    Commands,
}

impl Capability {
    /// Every one.
    pub const ALL: [Self; 5] = [
        Self::VoicePlay,
        Self::VoiceListen,
        Self::ChatPost,
        Self::ChatRead,
        Self::Commands,
    ];
}

impl core::fmt::Display for Capability {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(match self {
            Self::VoicePlay => "voice-play",
            Self::VoiceListen => "voice-listen",
            Self::ChatPost => "chat-post",
            Self::ChatRead => "chat-read",
            Self::Commands => "a [[command]]",
        })
    }
}

impl Capabilities {
    /// Whether the plugin asks for this one.
    #[must_use]
    pub fn has(&self, capability: Capability) -> bool {
        match capability {
            Capability::VoicePlay => self.voice_play,
            Capability::VoiceListen => self.voice_listen,
            Capability::ChatPost => self.chat_post,
            Capability::ChatRead => self.chat_read,
            Capability::Commands => self.commands,
        }
    }
}

/// `[limits]`: what the plugin asks for, within what the host of the server
/// allows. What the manifest does not name has the default of section 4.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Memory in MiB.
    pub memory_mb: u32,
    /// Files in MiB.
    pub disk_mb: u32,
    /// Percent of one processor core.
    pub processor_percent: u32,
    /// Connections and lookups open at a time.
    pub connections: u32,
}

/// `[[command]]`: something a member writes after a slash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// The name, without the slash.
    pub name: String,
    /// The key of what it does.
    pub summary: String,
    /// The key of what may follow the name; none for a command alone.
    pub arguments: Option<String>,
}

impl Manifest {
    /// Reads `plugin.toml`.
    ///
    /// # Errors
    ///
    /// A [`ManifestError`]: the text is no TOML or too long, or a key breaks
    /// a rule, which the error names. An unknown key is one, too.
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let mut root = Section::whole(table(source)?);
        let mut manifest = Self {
            face: FaceManifest::read(&mut root)?,
            capabilities: Capabilities::read(root.table("capabilities")?)?,
            limits: Limits::read(root.table("limits")?)?,
            settings: setting::read(root.tables("setting", MAX_SETTINGS)?)?,
        };
        manifest.capabilities.commands = !manifest.face.commands.is_empty();
        root.finish()?;
        Ok(manifest)
    }

    /// Every key of a text it names.
    pub fn text_keys(&self) -> impl Iterator<Item = &str> {
        let settings = self.settings.iter().flat_map(Setting::text_keys);
        self.face.text_keys().chain(settings)
    }

    /// Its texts, to be looked for in the files of a language.
    pub(crate) fn named(&self) -> Named<'_> {
        Named::new(&self.face.plugin.name, self.text_keys())
    }
}

impl FaceManifest {
    /// Reads the `face.toml` of a face. What it does not know there it leaves
    /// alone: a newer server may say more than an older client reads.
    pub(crate) fn parse(source: &str) -> Result<Self, ManifestError> {
        Self::read(&mut Section::whole(table(source)?).lenient())
    }

    fn read(root: &mut Section) -> Result<Self, ManifestError> {
        let mut plugin = root
            .table("plugin")?
            .ok_or_else(|| root.missing("plugin"))?;
        let about = About {
            id: plugin.need("id", |value| {
                let id = PluginId::parse(string(value)?);
                id.ok_or(Fault::Rule(
                    "has to be a reversed domain name such as org.example.game: \
                     2 to 8 parts of a-z, 0-9 and -, 64 characters at most",
                ))
            })?,
            version: plugin.need("version", version)?,
            api: plugin.need("api", api)?,
            name: plugin.need("name", text_key)?,
            summary: plugin.need("summary", text_key)?,
            publisher: plugin.need("publisher", |value| {
                Ok(text::server_name(string(value)?)?.into_owned())
            })?,
            notice: plugin.get("notice", text_key)?,
        };
        plugin.finish()?;
        Ok(Self {
            plugin: about,
            activity: root.table("activity")?.map(Activity::read).transpose()?,
            commands: commands(root.tables("command", MAX_COMMANDS)?)?,
        })
    }

    fn text_keys(&self) -> impl Iterator<Item = &str> {
        let commands = self
            .commands
            .iter()
            .flat_map(|command| [Some(&command.summary), command.arguments.as_ref()]);
        let About {
            name,
            summary,
            notice,
            ..
        } = &self.plugin;
        [Some(name), Some(summary), notice.as_ref()]
            .into_iter()
            .chain(commands)
            .flatten()
            .map(String::as_str)
    }

    /// As [`Manifest::named`].
    pub(crate) fn named(&self) -> Named<'_> {
        Named::new(&self.plugin.name, self.text_keys())
    }

    /// The file `face.toml`, the same for the same content.
    pub(crate) fn to_toml(&self) -> String {
        write::face(self)
    }
}

impl Activity {
    fn read(mut section: Section) -> Result<Self, ManifestError> {
        let activity = Self {
            channels: section.need("channels", channels)?,
            per_channel: section
                .get("per-channel", |value| whole(value, MAX_ACTIVITIES))?
                .unwrap_or(1),
            opens: section.need("opens", |value| match string(value)? {
                "page" => Ok(Opens::Page),
                "nothing" => Ok(Opens::Nothing),
                _ => Err(Fault::Rule("has to be \"page\" or \"nothing\"")),
            })?,
        };
        section.finish()?;
        Ok(activity)
    }
}

impl Capabilities {
    fn read(section: Option<Section>) -> Result<Self, ManifestError> {
        let Some(mut section) = section else {
            return Ok(Self::default());
        };
        let capabilities = Self {
            network: section.get("network", network)?.unwrap_or_default(),
            voice_play: section.get("voice-play", wanted)?.is_some(),
            voice_listen: section.get("voice-listen", wanted)?.is_some(),
            chat_post: section.get("chat-post", wanted)?.is_some(),
            chat_read: section.get("chat-read", wanted)?.is_some(),
            commands: false,
        };
        section.finish()?;
        Ok(capabilities)
    }
}

impl Limits {
    const DEFAULT: Self = Self {
        memory_mb: DEFAULT_MEMORY_MB,
        disk_mb: DEFAULT_DISK_MB,
        processor_percent: DEFAULT_PROCESSOR_PERCENT,
        connections: DEFAULT_CONNECTIONS,
    };

    fn read(section: Option<Section>) -> Result<Self, ManifestError> {
        let mut limits = Self::DEFAULT;
        let Some(mut section) = section else {
            return Ok(limits);
        };
        for (key, most, limit) in [
            ("memory-mb", MAX_MEMORY_MB, &mut limits.memory_mb),
            ("disk-mb", MAX_DISK_MB, &mut limits.disk_mb),
            (
                "processor-percent",
                MAX_PROCESSOR_PERCENT,
                &mut limits.processor_percent,
            ),
            ("connections", MAX_CONNECTIONS, &mut limits.connections),
        ] {
            if let Some(asked) = section.get(key, |value| whole(value, most))? {
                *limit = asked;
            }
        }
        section.finish()?;
        Ok(limits)
    }
}

fn table(source: &str) -> Result<Table, ManifestError> {
    if source.len() > MAX_MANIFEST_LEN {
        return Err(ManifestError::TooLong);
    }
    depth::check(source)?;
    source.parse().map_err(|error: toml::de::Error| {
        let at = error.span().map_or(0, |span| span.start);
        ManifestError::syntax(source, at, error.message())
    })
}

fn commands(sections: Vec<Section>) -> Result<Vec<Command>, ManifestError> {
    let mut names = HashSet::new();
    let mut commands = Vec::with_capacity(sections.len());
    for mut section in sections {
        let command = Command {
            name: section.need("name", |value| {
                let name = word(value, MAX_COMMAND_LEN)?;
                if names.insert(name.clone()) {
                    Ok(name)
                } else {
                    Err(Fault::Repeated)
                }
            })?,
            summary: section.need("summary", text_key)?,
            arguments: section.get("arguments", text_key)?,
        };
        section.finish()?;
        commands.push(command);
    }
    Ok(commands)
}

fn string(value: &Value) -> Result<&str, Fault> {
    value.as_str().ok_or(Fault::Kind("a text"))
}

fn array(value: &Value) -> Result<&[Value], Fault> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or(Fault::Kind("a list"))
}

/// A whole number from 1 to `most`.
fn whole(value: &Value, most: u32) -> Result<u32, Fault> {
    let number = value.as_integer().ok_or(Fault::Kind("a whole number"))?;
    u32::try_from(number)
        .ok()
        .filter(|number| (1..=most).contains(number))
        .ok_or(Fault::Range { least: 1, most })
}

fn flag(value: &Value) -> Result<bool, Fault> {
    value.as_bool().ok_or(Fault::Kind("true or false"))
}

/// A capability: asked for, or not mentioned.
fn wanted(value: &Value) -> Result<(), Fault> {
    if flag(value)? {
        Ok(())
    } else {
        Err(Fault::Rule("is true or left out"))
    }
}

/// Letters of an id, of a command, of the key of a setting.
fn is_word(text: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    !text.is_empty() && text.bytes().all(letter)
}

fn word(value: &Value, most: usize) -> Result<String, Fault> {
    let text = string(value)?;
    if text.len() > most {
        return Err(Fault::TooLong { most });
    }
    if !is_word(text) {
        return Err(Fault::Rule("has to be made of a-z, 0-9 and -"));
    }
    Ok(text.to_owned())
}

/// The key of a message in `l10n/`, as Fluent writes it.
fn text_key(value: &Value) -> Result<String, Fault> {
    let text = string(value)?;
    if text.len() > MAX_TEXT_KEY_LEN {
        return Err(Fault::TooLong {
            most: MAX_TEXT_KEY_LEN,
        });
    }
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    if !text.starts_with(|first: char| first.is_ascii_alphabetic()) || !text.bytes().all(letter) {
        return Err(Fault::Rule(
            "has to be the key of a message in l10n/: a letter, then letters, digits, - and _",
        ));
    }
    Ok(text.to_owned())
}

fn version(value: &Value) -> Result<Version, Fault> {
    let text = string(value)?;
    if text.len() > MAX_VERSION_LEN {
        return Err(Fault::TooLong {
            most: MAX_VERSION_LEN,
        });
    }
    Version::parse(text).map_err(|_| Fault::Rule("has to be a version such as 1.0.0"))
}

fn api(value: &Value) -> Result<ApiVersion, Fault> {
    let api = ApiVersion::parse(string(value)?).ok_or(Fault::Rule(
        "has to be a version of parties:plugin such as \"1.0\"",
    ))?;
    if api.runs_on(ApiVersion::CURRENT) {
        Ok(api)
    } else {
        Err(Fault::Api { api })
    }
}

fn channels(value: &Value) -> Result<Vec<ChannelKind>, Fault> {
    let mut channels = Vec::new();
    for value in array(value)? {
        let kind = match string(value)? {
            "voice" => ChannelKind::Voice,
            "text" => ChannelKind::Text,
            _ => return Err(Fault::Rule("has to name \"voice\", \"text\" or both")),
        };
        if channels.contains(&kind) {
            return Err(Fault::Repeated);
        }
        channels.push(kind);
    }
    if channels.is_empty() {
        return Err(Fault::Rule("has to name \"voice\", \"text\" or both"));
    }
    Ok(channels)
}

fn network(value: &Value) -> Result<Vec<NetworkRule>, Fault> {
    let entries = array(value)?;
    if entries.len() > MAX_NETWORK_RULES {
        return Err(Fault::TooMany {
            most: MAX_NETWORK_RULES,
        });
    }
    // The owner approves an entry as it is kept, and each once.
    let mut kept = HashSet::new();
    let read = |value| {
        let entry = string(value)?;
        let rule = NetworkRule::parse(entry).map_err(|error| Fault::Network {
            entry: crate::shown::shown(entry),
            error,
        })?;
        let entry = rule.to_string();
        if kept.insert(entry.clone()) {
            Ok(rule)
        } else {
            Err(Fault::NetworkTwice { entry })
        }
    };
    entries.iter().map(read).collect()
}
