//! What those who administer a party do with its plugins
//! (`docs/architecture/21-plugins.md` section 8): the values of
//! [`SessionHandle::list_plugins`](crate::SessionHandle::list_plugins),
//! [`read_plugin`](crate::SessionHandle::read_plugin) and
//! [`add_plugin`](crate::SessionHandle::add_plugin). Everything else is a
//! request ([`crate::Request`]).
//!
//! None of it is in the state of the session: whoever shows the plugins asks
//! for the list, and asks again every [`PLUGIN_LIST_INTERVAL`] while it is
//! seen, for the server tells nobody when somebody else changes something.
//!
//! [`PLUGIN_LIST_INTERVAL`]: crate::limits::plugin_admin::PLUGIN_LIST_INTERVAL

use std::path::PathBuf;

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{ApprovePlugin, PluginAbility, PluginPackageFault};
use thiserror::Error;

use crate::error::RequestError;
use crate::transfer::TransferError;
use crate::transfer::worker::Hashed;

/// The plugins of a party at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginList {
    /// The plugins, with their settings.
    pub plugins: Vec<ListedPlugin>,
    /// Larger than that of every list asked for before, by any handle of the
    /// session. Whoever gets two keeps the one with the larger number.
    pub number: u64,
}

/// The package of a plugin on this device: read and checked as the server
/// checks it, with what a person is asked about it. Nothing of it was sent.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginFile {
    /// The id of the plugin.
    pub id: String,
    /// Its name in the language that was asked for, or in English.
    pub name: String,
    /// The version in the file.
    pub version: String,
    /// Who made it, by its own word.
    pub publisher: String,
    /// All it asks for. What is `approved` the owner approved for the version
    /// the party has.
    pub abilities: Vec<PluginAbility>,
    /// The version the party has, which this one replaces. `None`: it has none.
    pub installed: Option<String>,
    /// The owner approved a version of it before. A plugin of which nothing was
    /// ever approved counts as new, also when the party has its file already.
    pub is_update: bool,
    /// Where the file is.
    pub path: PathBuf,
    /// The SHA-512 of the file as it was read. Another file is not sent, and
    /// nothing else is approved.
    pub sha512: [u8; 64],
    /// How many bytes it had then.
    pub size: u64,
}

impl PluginFile {
    /// What the file was when it was read.
    pub(crate) const fn read(&self) -> Hashed {
        Hashed {
            sha512: self.sha512,
            size: self.size,
        }
    }

    /// The approval of exactly this.
    pub(crate) fn approval(&self) -> ApprovePlugin {
        let abilities = self.abilities.iter();
        ApprovePlugin {
            plugin_id: self.id.clone(),
            version: self.version.clone(),
            capabilities: abilities.map(|one| one.capability.clone()).collect(),
            sha512: self.sha512.to_vec().into(),
        }
    }
}

/// Why a file is not shown as a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PluginFileError {
    /// It cannot be read, which says nothing about what is in it.
    #[error("the file cannot be read: {0:?}")]
    Io(std::io::ErrorKind),
    /// It is no plugin this server would take.
    #[error("{reason}")]
    Refused {
        /// What is wrong with it.
        fault: PluginPackageFault,
        /// The same for whoever made it, in English.
        reason: String,
    },
    /// Whether the party has the plugin already is not known.
    #[error("the plugins of the party are not known: {0}")]
    List(#[source] RequestError),
}

/// How far [`add_plugin`](crate::SessionHandle::add_plugin) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddStep {
    /// The file goes to the server.
    Sending {
        /// The bytes that went.
        sent: u64,
        /// The bytes of the file.
        of: u64,
    },
    /// The server has all of it, and checks it.
    Checking,
    /// It is installed, and the approval is on its way.
    Approving,
}

/// Why a plugin was not added. What it says of the party holds for what this
/// call did: somebody else may change something at any time.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum AddPluginError {
    /// The server does not take the package: it may be of another version than
    /// this client. The party is as it was before.
    #[error("the server refuses the package: {fault:?}")]
    Refused {
        /// What is wrong with it.
        fault: PluginPackageFault,
    },
    /// The file is another one than was shown, or cannot be read any more. The
    /// party is as it was before.
    #[error("the file is not the one that was read")]
    FileChanged,
    /// Another package is on its way to the server. Nothing of this one was
    /// sent.
    #[error("another package is on its way")]
    AnotherOnItsWay,
    /// The files of the plugin are being deleted, after somebody removed it. A
    /// little later there is room for it. The party is as it was before.
    #[error("the files of the plugin that was removed are still there")]
    StillRemoving,
    /// The party has as many plugins as it may, and stays as it was before.
    #[error("the party has as many plugins as it may")]
    Full,
    /// The party has something else than was shown, by somebody else: nothing
    /// was approved.
    #[error("the party has another package of the plugin than the one that was shown")]
    NotWhatWasShown,
    /// The connection was lost. The plugin may be there or not, and approved or
    /// not: the list says.
    #[error("the connection was lost")]
    Disconnected,
    /// The plugin is there. The server did not take the approval, or did not
    /// answer to it: the list says how it stands.
    #[error("the plugin is not approved: {0}")]
    NotApproved(#[source] RequestError),
    /// Something else. After `Refused` the party is as it was before. After any
    /// other, as `TimedOut` or `Reset`, the server may have had all of the file
    /// by then: the plugin may be there, without its approval. The list says.
    #[error(transparent)]
    Failed(TransferError),
}
