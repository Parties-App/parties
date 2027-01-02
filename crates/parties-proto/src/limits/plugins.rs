//! The bounds of plugins on the wire (03 section 9; 21 sections 3 and 8).
//! `parties-plugin-api` holds manifests and packages to the same numbers.

use core::time::Duration;

/// How many plugins a server has at most (21 section 4.3).
pub const MAX_PLUGINS: usize = 32;

/// The largest package, in bytes (21 section 7).
pub const MAX_PLUGIN_PACKAGE_LEN: usize = 64 * 1024 * 1024;

/// The longest id of a plugin, in characters, which are ASCII (21
/// section 3).
pub const MAX_PLUGIN_ID_LEN: usize = 64;

/// The longest version of a plugin, in characters, which are ASCII (21
/// section 3).
pub const MAX_PLUGIN_VERSION_LEN: usize = 64;

/// How many settings a plugin has at most (21 section 3).
pub const MAX_PLUGIN_SETTINGS: usize = 32;

/// How many of them one `ConfigurePlugin` changes: all.
pub const MAX_PLUGIN_SETTING_CHANGES: usize = MAX_PLUGIN_SETTINGS;

/// The longest key of a setting and value of a choice, in characters, which
/// are ASCII (21 section 3).
pub const MAX_PLUGIN_SETTING_KEY_LEN: usize = 32;

/// How many characters a text or a secret has at most (21 section 3).
pub const MAX_PLUGIN_SETTING_CHARS: usize = 1024;

/// The longest value of a setting, in bytes: a text of
/// [`MAX_PLUGIN_SETTING_CHARS`] in any script, or the ids of as many roles as
/// a server has.
pub const MAX_PLUGIN_SETTING_LEN: usize = 8 * 1024;

/// How many values a choice has at most (21 section 3).
pub const MAX_PLUGIN_CHOICES: usize = 32;

/// How many entries `network` of a manifest has at most (21 section 3).
pub const MAX_PLUGIN_NETWORK_RULES: usize = 32;

/// How many capabilities a plugin asks for at most: every entry of
/// `network`, and the six others.
pub const MAX_PLUGIN_CAPABILITIES: usize = MAX_PLUGIN_NETWORK_RULES + 6;

/// The longest capability, in bytes: a name of 253 characters with what
/// stands before and behind it.
pub const MAX_PLUGIN_CAPABILITY_LEN: usize = 300;

/// How many channels `SetPluginChannels` names at most: more than a server
/// has.
pub const MAX_PLUGIN_CHANNELS: usize = 1000;

/// How many plugins that come with a server it offers at most (21 section 6.2).
pub const MAX_PLUGINS_INCLUDED: usize = MAX_PLUGINS;

/// How many entries the page of `ListPlugins` has at most: every plugin with
/// every setting, and every one that comes with the server.
pub const MAX_PLUGIN_PAGE_ENTRIES: usize =
    MAX_PLUGINS * (1 + MAX_PLUGIN_SETTINGS) + MAX_PLUGINS_INCLUDED;

/// What a client holds of the list of the plugins at most, in bytes: what the
/// values take in memory, which is more than on the wire. The largest list there
/// is fits.
pub const MAX_PLUGIN_LIST_MEMORY: usize = 40 * 1024 * 1024;

/// How many commands a plugin has at most (21 section 3).
pub const MAX_PLUGIN_COMMANDS: usize = 16;

/// The longest name of a command, in characters, which are ASCII (21
/// section 3).
pub const MAX_PLUGIN_COMMAND_LEN: usize = 32;

/// How many characters may be written behind the name of a command.
pub const MAX_PLUGIN_COMMAND_ARGUMENT_CHARS: usize = 1000;

/// How many characters a plugin may answer a command with (21 section 4.3).
pub const MAX_PLUGIN_ANSWER_CHARS: usize = 1000;

/// How many commands of one member are under way at a time (21 section 6).
pub const MAX_PLUGIN_COMMANDS_UNDER_WAY: usize = 2;

/// How many activities a server has at a time (21 section 4.3).
pub const MAX_ACTIVITIES: usize = 64;

/// How many of them one member started, of those they see (21 section 4.3).
pub const MAX_ACTIVITIES_STARTED: usize = 4;

/// How many characters the status of an activity has at most, and an argument
/// of it (21 section 4.3).
pub const MAX_ACTIVITY_STATUS_CHARS: usize = 128;

/// How many arguments a message of a plugin has at most (21 section 4.3).
pub const MAX_PLUGIN_TEXT_ARGUMENTS: usize = 8;

/// The longest name of a message of a plugin and of an argument of one, in
/// characters.
pub const MAX_PLUGIN_TEXT_KEY_CHARS: usize = 64;

/// The last moment a message of a plugin can name, in milliseconds since the
/// Unix epoch: the end of the year 9999 (21 section 4.3).
pub const MAX_PLUGIN_MOMENT_MS: u64 = 253_402_300_799_999;

/// How many lines of the log of a plugin `FetchPluginLog` gives at most (21
/// section 6).
pub const MAX_PLUGIN_LOG_LINES: usize = 200;

/// The longest line of such a log, in bytes (21 section 4.3).
pub const MAX_PLUGIN_LOG_LINE_LEN: usize = 1024;

/// How many bytes all lines of one answer have together, with
/// [`PLUGIN_LOG_LINE_COST`] for each: with it the answer fits a control
/// frame.
pub const MAX_PLUGIN_LOG_LEN: usize = 48 * 1024;

/// What a line counts beside its text: its time, who wrote it and how long it
/// is.
pub const PLUGIN_LOG_LINE_COST: usize = 32;

/// How long a server waits for the bytes of a package it was announced (03
/// section 7).
pub const PLUGIN_UPLOAD_WAIT: Duration = Duration::from_secs(60);
