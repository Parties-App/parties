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

use std::collections::BTreeSet;
use std::path::PathBuf;

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    ApprovePlugin, PluginAbility, PluginIncluded, PluginInfo, PluginPackageFault, PluginState,
};
use thiserror::Error;

use crate::error::RequestError;
use crate::transfer::TransferError;
use crate::transfer::worker::Hashed;

/// The plugins of a party at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginList {
    /// The plugins, with their settings.
    pub plugins: Vec<ListedPlugin>,
    /// What comes with the server and can be added: new plugins, and updates of
    /// those above. See [`PluginList::included`].
    pub included: Vec<PluginIncluded>,
    /// The server has just started and still reads what it comes with: none of
    /// it is in `included` yet, and a list a moment later may have it.
    pub is_reading_included: bool,
    /// Larger than that of every list asked for before, by any handle of the
    /// session. Whoever gets two keeps the one with the larger number.
    pub number: u64,
}

impl PluginList {
    /// One that comes with the server, as a person is asked about it and as
    /// [`add_plugin`](crate::SessionHandle::add_plugin) takes it. `None`: the
    /// server does not offer it.
    #[must_use]
    pub fn included(&self, id: &str) -> Option<PluginFile> {
        let included = self.included.iter().find(|one| one.id == id)?;
        let installed = self.plugins.iter().find(|one| one.info.id == id);
        let mut file = PluginFile {
            id: included.id.clone(),
            name: included.name.clone(),
            version: included.version.clone(),
            publisher: included.publisher.clone(),
            abilities: included.abilities.clone(),
            installed: None,
            path: None,
            sha512: included.sha512[..].try_into().ok()?,
            size: included.size,
        };
        file.replaces(installed.map(|one| InstalledPlugin::from(&one.info)));
        Some(file)
    }
}

/// What the party has of a plugin, as far as a person is asked about it: which
/// package, and what was approved of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledPlugin {
    /// Its version.
    pub version: String,
    /// The SHA-512 of its package.
    pub sha512: Vec<u8>,
    /// The owner approved a version of it before. A plugin of which nothing was
    /// ever approved counts as new, though the party has a package of it.
    pub was_approved: bool,
    /// The capabilities that are approved. Empty while the server reads the
    /// package.
    pub approved: BTreeSet<String>,
}

impl From<&PluginInfo> for InstalledPlugin {
    fn from(info: &PluginInfo) -> Self {
        let abilities = info.abilities.iter();
        Self {
            version: info.version.clone(),
            sha512: info.sha512.to_vec(),
            was_approved: info.is_update,
            approved: abilities
                .filter(|ability| ability.approved)
                .map(|ability| ability.capability.clone())
                .collect(),
        }
    }
}

/// The package of a plugin: on this device, read and checked as the server
/// checks it, or one that comes with the server. With what a person is asked
/// about it; nothing of it was sent or installed.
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
    /// What the party had of it when this was read, which this one replaces.
    /// `None`: nothing.
    pub installed: Option<InstalledPlugin>,
    /// Where the file is on this device. `None`: it comes with the server.
    pub path: Option<PathBuf>,
    /// The SHA-512 of the file as it was read. Another file is not sent, and
    /// nothing else is approved.
    pub sha512: [u8; 64],
    /// How many bytes it had then.
    pub size: u64,
}

impl PluginFile {
    /// Whether it is another version of a plugin the owner approved before. If
    /// not it is a new one.
    pub fn is_update(&self) -> bool {
        let installed = self.installed.as_ref();
        installed.is_some_and(|installed| installed.was_approved)
    }

    /// This package takes the place of `installed`, and what is approved of that
    /// is approved of this one.
    pub(crate) fn replaces(&mut self, installed: Option<InstalledPlugin>) {
        for ability in &mut self.abilities {
            let approved = installed.as_ref().map(|installed| &installed.approved);
            ability.approved = approved.is_some_and(|all| all.contains(&ability.capability));
        }
        self.installed = installed;
    }

    /// The party has this very package by now, and the person who was asked
    /// about the file has answered all there is to ask of it: nothing is open but
    /// what they were shown as new.
    pub(crate) fn has_arrived(&self, now: &PluginInfo) -> bool {
        let is_read = !matches!(
            now.state(),
            PluginState::Checking | PluginState::Unreadable | PluginState::InstallAgain
        );
        let approved = InstalledPlugin::from(now).approved;
        let abilities = self.abilities.iter();
        let mut open = abilities.filter(|one| !approved.contains(&one.capability));
        is_read && now.sha512[..] == self.sha512 && open.all(|one| !one.approved)
    }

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
    /// The file is another one than was shown, or cannot be read any more; or the
    /// server does not come with this package any more. The party is as it was
    /// before.
    #[error("the file is not the one that was read")]
    FileChanged,
    /// Another package is on its way to the server, which took nothing of this
    /// one.
    #[error("another package is on its way")]
    AnotherOnItsWay,
    /// The party has something else of the plugin than when the file was read:
    /// another package, or none, or another approval. Nothing was sent. What a
    /// person was asked does not hold any more: the file is to be read again.
    #[error("the party has something else of the plugin than when the file was read")]
    PartyChanged,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that cannot read what it has of a plugin has nothing of it,
    /// though it names the hash: the file goes there once more.
    #[test]
    fn a_package_the_server_cannot_read_has_not_arrived() {
        let file = PluginFile {
            id: "org.example.sketch".to_owned(),
            name: "Sketch".to_owned(),
            version: "1.0.0".to_owned(),
            publisher: String::new(),
            abilities: Vec::new(),
            installed: None,
            path: None,
            sha512: [7; 64],
            size: 1,
        };
        for (state, has_arrived) in [
            (PluginState::Off, true),
            (PluginState::NeedsSettings, true),
            (PluginState::Checking, false),
            (PluginState::Unreadable, false),
            (PluginState::InstallAgain, false),
        ] {
            let now = PluginInfo {
                sha512: file.sha512.to_vec().into(),
                state: state.into(),
                ..PluginInfo::default()
            };
            assert_eq!(file.has_arrived(&now), has_arrived, "{state:?}");
        }
    }
}
