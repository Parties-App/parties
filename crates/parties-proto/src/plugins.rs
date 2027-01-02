//! What the messages of plugins may hold
//! (`docs/architecture/21-plugins.md` sections 6 and 8): counts, lengths and
//! what has to be there. The server checks what clients ask, a client what a
//! server lists.
//!
//! What an id, a capability or the value of a setting looks like is the
//! concern of `parties-plugin-api`, which reads the packages.

mod activities;
mod device;
mod list;
pub mod page;
mod reach;
mod readable;

use core::fmt;
use std::collections::HashSet;

use prost::Message as _;
use thiserror::Error;
use zeroize::Zeroize as _;

use crate::limits::{
    CONTENT_HASH_LEN, MAX_CONTROL_FRAME_LEN, MAX_PLUGIN_CAPABILITIES, MAX_PLUGIN_CAPABILITY_LEN,
    MAX_PLUGIN_CHANNELS, MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_COMMANDS, MAX_PLUGIN_ID_LEN,
    MAX_PLUGIN_LOG_LEN, MAX_PLUGIN_LOG_LINE_LEN, MAX_PLUGIN_LOG_LINES, MAX_PLUGIN_PACKAGE_LEN,
    MAX_PLUGIN_SETTING_CHANGES, MAX_PLUGIN_SETTING_KEY_LEN, MAX_PLUGIN_SETTING_LEN,
    MAX_PLUGIN_VERSION_LEN, PLUGIN_LOG_LINE_COST,
};
use crate::v2::client_frame::Body;
use crate::v2::plugin_setting_change::Value;
use crate::v2::{
    ApprovePlugin, ClientFrame, ConfigurePlugin, FetchPluginLogResult, InstallIncludedPlugin,
    InstallPlugin, Plugin, PluginLogLine, PluginPart, PluginSecret, SetPluginChannels,
};

pub use self::activities::{
    check_activity, check_answer, check_answer_text, check_command, check_status, check_text,
    check_timed,
};
pub use self::device::is_device;
pub(crate) use self::list::ListReader;
pub use self::list::{ListedPlugin, PluginListing, listed, page, turned_all_off};
pub use self::reach::is_all_of_the_internet;
pub use self::readable::{Lines, readable};

/// Why a message about plugins is refused. It names what is wrong and never
/// quotes a value.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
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
    /// The value for a setting is longer than that of any may be.
    #[error("the value for {key} has more than {MAX_PLUGIN_SETTING_LEN} bytes")]
    SettingTooLong {
        /// The key of the setting.
        key: String,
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

/// Wherever the message goes, what the secret says goes with it. The frame it
/// travels in is wiped by nobody: it is one of the many buffers of a
/// connection.
impl Drop for PluginSecret {
    fn drop(&mut self) {
        self.value.zeroize();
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

/// Checks `InstallIncludedPlugin`.
///
/// # Errors
///
/// A [`PluginError`]: the id is missing or too long, or a hash is none.
pub fn check_install_included(request: &InstallIncludedPlugin) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    check_hash(&request.sha512)?;
    if request.installed_sha512.is_empty() {
        return Ok(());
    }
    check_hash(&request.installed_sha512)
}

/// Checks `ApprovePlugin`.
///
/// # Errors
///
/// A [`PluginError`]: the version or the hash is missing, or there are too many
/// capabilities, or one of them is too long or there twice.
pub fn check_approve(request: &ApprovePlugin) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    present("the version", &request.version, MAX_PLUGIN_VERSION_LEN)?;
    check_hash(&request.sha512)?;
    check_capabilities(request.capabilities.iter().map(String::as_str))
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
        if value.len() > MAX_PLUGIN_SETTING_LEN {
            return Err(PluginError::SettingTooLong {
                key: change.key.clone(),
            });
        }
    }
    Ok(())
}

/// Whether the frame of this request has room for it, whatever its number is:
/// each value keeps its own bound, and all of them together may still be more
/// text than one request carries.
#[must_use]
pub fn fits_a_request(request: ConfigurePlugin) -> bool {
    let frame = ClientFrame {
        request_id: u32::MAX,
        body: Some(Body::ConfigurePlugin(request)),
        ..ClientFrame::default()
    };
    frame.encoded_len() <= MAX_CONTROL_FRAME_LEN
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
    count("channels", plugin.channel_ids.len(), MAX_PLUGIN_CHANNELS)?;
    check_commands(&plugin.commands)
}

fn check_part(part: &PluginPart) -> Result<(), PluginError> {
    check_install(&InstallPlugin {
        size: part.size,
        sha512: part.sha512.clone(),
    })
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

fn check_capabilities<'a>(
    capabilities: impl ExactSizeIterator<Item = &'a str>,
) -> Result<(), PluginError> {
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

fn check_commands(commands: &[String]) -> Result<(), PluginError> {
    count("commands", commands.len(), MAX_PLUGIN_COMMANDS)?;
    let mut commands = commands.iter();
    commands.try_for_each(|name| present("the name of a command", name, MAX_PLUGIN_COMMAND_LEN))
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
