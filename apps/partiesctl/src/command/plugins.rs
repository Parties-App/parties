//! The commands about plugins.

use std::path::PathBuf;

use super::Secret;

/// What a setting of a plugin is to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetTo {
    /// The value of the command line. Kept as a secret: whether the setting
    /// is one, only the server can say.
    Given(Secret),
    /// None was given: for a secret, it is asked for.
    Asked,
    /// `--unset`: what the plugin itself says, or nothing.
    Unset,
}

/// Where the package of `plugins install` is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageFrom {
    /// In a file of this device.
    File(PathBuf),
    /// It comes with the server.
    Server {
        /// The plugin.
        id: String,
        /// `--included`: no file is meant, also when one has this name.
        is_certain: bool,
    },
}

/// `plugins ...`
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginCommand {
    /// `plugins list`
    List,
    /// `plugins install PACKAGE [--included]`
    Install {
        /// The package.
        package: PackageFrom,
    },
    /// `plugins approve ID`
    Approve {
        /// The plugin.
        id: String,
        /// `--yes`: nobody is asked.
        yes: bool,
    },
    /// `plugins set ID KEY [VALUE]`
    Set {
        /// The plugin.
        id: String,
        /// The setting.
        key: String,
        /// What it is to be.
        value: SetTo,
    },
    /// `plugins channels ID CHANNEL ...`
    Channels {
        /// The plugin.
        id: String,
        /// Every channel it is to work in.
        channels: Vec<u64>,
    },
    /// `plugins on ID`, `plugins off ID`
    Enable {
        /// The plugin.
        id: String,
        /// On or off.
        enabled: bool,
    },
    /// `plugins log ID`
    Log {
        /// The plugin.
        id: String,
    },
    /// `plugins activities`
    Activities,
    /// `plugins end ACTIVITY`
    End {
        /// The activity.
        activity: u64,
    },
    /// `plugins remove ID`
    Remove {
        /// The plugin.
        id: String,
        /// Its folder stays.
        keep_files: bool,
    },
}
