//! What the messages of plugins may hold
//! (`docs/architecture/21-plugins.md` sections 6 and 8): counts, lengths and
//! what has to be there. The server checks what clients ask, a client what a
//! server lists.
//!
//! What an id, a capability or the value of a setting looks like is the
//! concern of `parties-plugin-api`, which reads the packages.

mod activities;
pub mod page;
mod readable;

use core::fmt;
use std::collections::HashSet;

use thiserror::Error;

use crate::limits::{
    CONTENT_HASH_LEN, MAX_NAME_CHARS, MAX_PLUGIN_CAPABILITIES, MAX_PLUGIN_CAPABILITY_LEN,
    MAX_PLUGIN_CHANNELS, MAX_PLUGIN_CHOICES, MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_COMMANDS,
    MAX_PLUGIN_ID_LEN, MAX_PLUGIN_LOG_LEN, MAX_PLUGIN_LOG_LINE_LEN, MAX_PLUGIN_LOG_LINES,
    MAX_PLUGIN_PACKAGE_LEN, MAX_PLUGIN_SETTING_CHANGES, MAX_PLUGIN_SETTING_KEY_LEN,
    MAX_PLUGIN_SETTING_LEN, MAX_PLUGIN_SETTINGS, MAX_PLUGIN_VERSION_LEN, MAX_PLUGINS,
    PLUGIN_LOG_LINE_COST,
};
use crate::v2::plugin_entry::Kind;
use crate::v2::plugin_setting_change::Value;
use crate::v2::{
    ApprovePlugin, ConfigurePlugin, FetchPluginLogResult, InstallPlugin, Plugin, PluginEntry,
    PluginInfo, PluginLogLine, PluginPage, PluginPart, PluginSecret, PluginSetting,
    SetPluginChannels,
};

pub use self::activities::{
    check_activity, check_answer, check_answer_text, check_command, check_status, check_text,
    check_timed,
};
pub use self::readable::{Lines, readable};

/// The longest text of a list that is for people, in bytes: 200 characters
/// in any script (21 section 3).
const MAX_WORDS_LEN: usize = 200 * 4;

/// The longest name of a plugin or publisher, in bytes.
const MAX_NAME_LEN: usize = MAX_NAME_CHARS * 4;

/// Why a message about plugins is refused. It names what is wrong and never
/// quotes a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PluginError {
    /// Something has to be there.
    #[error("{0} is missing")]
    Missing(&'static str),
    /// A text is too long.
    #[error("{what} has {len} bytes; at most {max} are allowed")]
    TooLong {
        /// Which text.
        what: &'static str,
        /// How many bytes it has.
        len: usize,
        /// How many it may have.
        max: usize,
    },
    /// A text for people is too long.
    #[error("{what} has {found} characters; at most {most} are allowed")]
    TooManyChars {
        /// Which text.
        what: &'static str,
        /// How many characters it has.
        found: usize,
        /// How many it may have.
        most: usize,
    },
    /// There are too many of something.
    #[error("{found} {what}; at most {max} are allowed")]
    TooMany {
        /// Of what.
        what: &'static str,
        /// How many there are.
        found: usize,
        /// How many there may be.
        max: usize,
    },
    /// Something is there twice.
    #[error("{0} is named twice")]
    Repeated(&'static str),
    /// A hash does not have the length of a SHA-512.
    #[error("a hash of {len} bytes; a SHA-512 has 64")]
    BadHash {
        /// The length of the hash.
        len: usize,
    },
    /// The announced size is 0 or above the limit.
    #[error("an announced size of {size} bytes; a package has 1 to {MAX_PLUGIN_PACKAGE_LEN}")]
    BadSize {
        /// The size announced.
        size: u64,
    },
    /// A number is infinite, or none at all.
    #[error("a number is not finite")]
    NotFinite,
    /// A moment nobody writes the year of with four digits.
    #[error("a moment lies behind the year 9999")]
    LateMoment,
    /// Something passes backwards, or stands still outside of its time.
    #[error("what passes ends before it begins, or stands still outside of that")]
    BadTime,
    /// A setting in a list has no plugin before it.
    #[error("a setting without its plugin")]
    Stray,
}

/// The value is left out: what a client sends here is a key or a password.
impl fmt::Debug for PluginSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PluginSecret(..)")
    }
}

/// Checks the id of a plugin as far as this crate can: there is one, and it
/// is not too long.
///
/// # Errors
///
/// [`PluginError::Missing`] or [`PluginError::TooLong`].
pub fn check_id(id: &str) -> Result<(), PluginError> {
    present("the id of the plugin", id, MAX_PLUGIN_ID_LEN)
}

/// Checks what `InstallPlugin` announces.
///
/// # Errors
///
/// [`PluginError::BadHash`] or [`PluginError::BadSize`].
pub fn check_install(request: &InstallPlugin) -> Result<(), PluginError> {
    check_hash(&request.sha512)?;
    let fits = usize::try_from(request.size)
        .is_ok_and(|size| (1..=MAX_PLUGIN_PACKAGE_LEN).contains(&size));
    if fits {
        Ok(())
    } else {
        Err(PluginError::BadSize { size: request.size })
    }
}

/// Checks `ApprovePlugin`.
///
/// # Errors
///
/// A [`PluginError`]: the version is missing, or there are too many
/// capabilities, or one of them is too long or there twice.
pub fn check_approve(request: &ApprovePlugin) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    present("the version", &request.version, MAX_PLUGIN_VERSION_LEN)?;
    check_capabilities(&request.capabilities)
}

/// Checks `ConfigurePlugin`.
///
/// # Errors
///
/// A [`PluginError`]: there is no change or too many, a key is missing, too
/// long or there twice, or a value is too long.
pub fn check_configure(request: &ConfigurePlugin) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    if request.changes.is_empty() {
        return Err(PluginError::Missing("a setting to change"));
    }
    count(
        "settings",
        request.changes.len(),
        MAX_PLUGIN_SETTING_CHANGES,
    )?;
    let mut keys = HashSet::new();
    for change in &request.changes {
        present(
            "the key of a setting",
            &change.key,
            MAX_PLUGIN_SETTING_KEY_LEN,
        )?;
        if !keys.insert(change.key.as_str()) {
            return Err(PluginError::Repeated("a setting"));
        }
        let value = match &change.value {
            Some(Value::Text(text)) => text,
            Some(Value::Secret(secret)) => &secret.value,
            None => continue,
        };
        within("the value of a setting", value, MAX_PLUGIN_SETTING_LEN)?;
    }
    Ok(())
}

/// Checks `SetPluginChannels`.
///
/// # Errors
///
/// A [`PluginError`]: there are too many channels, or one is there twice.
pub fn check_channels(request: &SetPluginChannels) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    count("channels", request.channel_ids.len(), MAX_PLUGIN_CHANNELS)?;
    let mut ids = HashSet::new();
    if request.channel_ids.iter().all(|id| ids.insert(id)) {
        Ok(())
    } else {
        Err(PluginError::Repeated("a channel"))
    }
}

/// Checks a plugin of `Ready` or of `PluginChanged`.
///
/// # Errors
///
/// A [`PluginError`] with the first rule that is broken.
pub fn check_plugin(plugin: &Plugin) -> Result<(), PluginError> {
    check_id(&plugin.id)?;
    present("the version", &plugin.version, MAX_PLUGIN_VERSION_LEN)?;
    let face = plugin.face.as_ref();
    let face = face.ok_or(PluginError::Missing("the face of the plugin"))?;
    for part in [Some(face), plugin.assets.as_ref(), plugin.code.as_ref()] {
        part.map(check_part).transpose()?;
    }
    count("commands", plugin.commands.len(), MAX_PLUGIN_COMMANDS)?;
    for command in &plugin.commands {
        present("the name of a command", command, MAX_PLUGIN_COMMAND_LEN)?;
    }
    Ok(())
}

fn check_part(part: &PluginPart) -> Result<(), PluginError> {
    check_install(&InstallPlugin {
        size: part.size,
        sha512: part.sha512.clone(),
    })
}

/// A plugin of the list with its settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedPlugin {
    /// The plugin.
    pub info: PluginInfo,
    /// Its settings, in the order of the manifest.
    pub settings: Vec<PluginSetting>,
}

/// The page of `ListPlugins` for these plugins.
#[must_use]
pub fn page(plugins: Vec<ListedPlugin>) -> PluginPage {
    let entries = plugins.into_iter().flat_map(|plugin| {
        let settings = plugin.settings.into_iter().map(Kind::Setting);
        core::iter::once(Kind::Plugin(plugin.info)).chain(settings)
    });
    PluginPage {
        entries: entries
            .map(|kind| PluginEntry { kind: Some(kind) })
            .collect(),
    }
}

/// The plugins of a page. An entry of a kind this version does not know is
/// passed over. A plugin that breaks a rule costs nobody the others: of it
/// only the id is left, in no state, with the rule as the reason.
///
/// # Errors
///
/// A [`PluginError`]: there are too many plugins, or a setting comes before
/// every plugin.
pub fn listed(page: PluginPage) -> Result<Vec<ListedPlugin>, PluginError> {
    let mut plugins: Vec<ListedPlugin> = Vec::new();
    // Whether the last of them keeps the rules so far.
    let mut is_sound = true;
    for entry in page.entries {
        let checked = match entry.kind {
            Some(Kind::Plugin(info)) => {
                count("plugins", plugins.len() + 1, MAX_PLUGINS)?;
                is_sound = true;
                let checked = check_info(&info);
                plugins.push(ListedPlugin {
                    info,
                    settings: Vec::new(),
                });
                checked
            }
            Some(Kind::Setting(setting)) => {
                let plugin = plugins.last_mut().ok_or(PluginError::Stray)?;
                if !is_sound {
                    continue;
                }
                let checked = check_setting(&setting);
                plugin.settings.push(setting);
                checked.and_then(|()| count("settings", plugin.settings.len(), MAX_PLUGIN_SETTINGS))
            }
            None => continue,
        };
        if let (Err(error), Some(plugin)) = (checked, plugins.last_mut()) {
            is_sound = false;
            *plugin = unsound(&plugin.info, error);
        }
    }
    Ok(plugins)
}

/// What is left of a plugin that breaks a rule.
fn unsound(info: &PluginInfo, error: PluginError) -> ListedPlugin {
    let id = &info.id[..info.id.floor_char_boundary(MAX_PLUGIN_ID_LEN)];
    ListedPlugin {
        info: PluginInfo {
            id: id.to_owned(),
            enabled: info.enabled,
            reason: format!("this program cannot read what the server says of it: {error}"),
            ..PluginInfo::default()
        },
        settings: Vec::new(),
    }
}

/// The answer to `FetchPluginLog`: as many of the last of these lines as it
/// may have. They come with the oldest first.
#[must_use]
pub fn log(mut lines: Vec<PluginLogLine>) -> FetchPluginLogResult {
    let mut len = 0;
    let fitting = lines.iter().rev().take(MAX_PLUGIN_LOG_LINES);
    let fitting = fitting.take_while(|line| {
        len += line.text.len() + PLUGIN_LOG_LINE_COST;
        len <= MAX_PLUGIN_LOG_LEN
    });
    let first = lines.len() - fitting.count();
    FetchPluginLogResult {
        lines: lines.split_off(first),
    }
}

/// Checks the log of a plugin a server gave.
///
/// # Errors
///
/// A [`PluginError`]: there are too many lines, or one is too long.
pub fn check_log(log: &FetchPluginLogResult) -> Result<(), PluginError> {
    count("lines", log.lines.len(), MAX_PLUGIN_LOG_LINES)?;
    let mut lines = log.lines.iter();
    lines.try_for_each(|line| within("a line of the log", &line.text, MAX_PLUGIN_LOG_LINE_LEN))
}

fn check_info(info: &PluginInfo) -> Result<(), PluginError> {
    check_id(&info.id)?;
    within("the version", &info.version, MAX_PLUGIN_VERSION_LEN)?;
    within("the name", &info.name, MAX_NAME_LEN)?;
    within("the summary", &info.summary, MAX_WORDS_LEN)?;
    within("the notice", &info.notice, MAX_WORDS_LEN)?;
    within("the publisher", &info.publisher, MAX_NAME_LEN)?;
    within("the reason", &info.reason, MAX_WORDS_LEN)?;
    check_capabilities(&info.capabilities)?;
    check_capabilities(&info.unapproved)?;
    count("channels", info.channel_ids.len(), MAX_PLUGIN_CHANNELS)
}

fn check_setting(setting: &PluginSetting) -> Result<(), PluginError> {
    present(
        "the key of a setting",
        &setting.key,
        MAX_PLUGIN_SETTING_KEY_LEN,
    )?;
    within("the label of a setting", &setting.label, MAX_WORDS_LEN)?;
    within("the hint of a setting", &setting.hint, MAX_WORDS_LEN)?;
    within(
        "the value of a setting",
        &setting.value,
        MAX_PLUGIN_SETTING_LEN,
    )?;
    count("choices", setting.choices.len(), MAX_PLUGIN_CHOICES)?;
    if ![setting.least, setting.most, setting.step]
        .iter()
        .all(|number| number.is_finite())
    {
        return Err(PluginError::NotFinite);
    }
    for choice in &setting.choices {
        present("a choice", choice, MAX_PLUGIN_SETTING_KEY_LEN)?;
    }
    Ok(())
}

fn check_capabilities(capabilities: &[String]) -> Result<(), PluginError> {
    count("capabilities", capabilities.len(), MAX_PLUGIN_CAPABILITIES)?;
    let mut seen = HashSet::new();
    for capability in capabilities {
        present("a capability", capability, MAX_PLUGIN_CAPABILITY_LEN)?;
        if !seen.insert(capability) {
            return Err(PluginError::Repeated("a capability"));
        }
    }
    Ok(())
}

fn check_hash(hash: &[u8]) -> Result<(), PluginError> {
    if hash.len() == CONTENT_HASH_LEN {
        Ok(())
    } else {
        Err(PluginError::BadHash { len: hash.len() })
    }
}

fn present(what: &'static str, text: &str, max: usize) -> Result<(), PluginError> {
    if text.is_empty() {
        return Err(PluginError::Missing(what));
    }
    within(what, text, max)
}

fn within(what: &'static str, text: &str, max: usize) -> Result<(), PluginError> {
    let len = text.len();
    if len > max {
        Err(PluginError::TooLong { what, len, max })
    } else {
        Ok(())
    }
}

fn count(what: &'static str, found: usize, max: usize) -> Result<(), PluginError> {
    if found > max {
        Err(PluginError::TooMany { what, found, max })
    } else {
        Ok(())
    }
}
