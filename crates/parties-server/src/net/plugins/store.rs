//! The packages and folders of plugins on disk
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! ```text
//! plugins/
//!   app.parties.music/
//!     package.pplug     the package that is installed
//!     package.old       the one before, until the next start or update
//!     files/            what the plugin keeps
//!   incoming/           packages on their way
//!   notes               what the server writes down about them
//! ```
//!
//! A folder is named by a [`PluginId`], which is safe as a name on every
//! system and has a dot in it, so that none is ever `incoming`.
//!
//! The database says which package is installed, by its hash. One of the two
//! may be behind at a start: the server stopped between the file and the
//! database, or the machine lost its power and with it the last the database
//! wrote. So the package before stays until then, and
//! [`PluginStore::read_installed`] takes the one the database means.
//!
//! Nothing in here keeps a server from starting. What cannot be tidied up is
//! told in the log and tried again at the next start.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use parties_plugin_api::manifest::PluginId;
use parties_plugin_api::{Package, PackageError};
use parties_proto::limits::{CONTENT_HASH_LEN, MAX_PLUGIN_PACKAGE_LEN};
use sha2::{Digest, Sha512};

use crate::ids::PluginNumber;
use crate::plugins::{InstalledPlugin, PluginFacts};

const PACKAGE: &str = "package.pplug";
const PACKAGE_BEFORE: &str = "package.old";
const FILES: &str = "files";
const INCOMING: &str = "incoming";

/// Why a file is not the package it should be.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NotThePackage {
    #[error("the folder of the plugins cannot be read: {0}")]
    Folder(#[source] io::Error),
    #[error("it cannot be read: {0}")]
    Read(#[from] io::Error),
    #[error("it does not have the hash it should have")]
    Hash,
    #[error(transparent)]
    Broken(#[from] PackageError),
}

impl NotThePackage {
    /// Whether the package is not there, or another file in its place. For
    /// every other reason it may be whole.
    pub fn is_lost(&self) -> bool {
        match self {
            Self::Read(error) => error.kind() == io::ErrorKind::NotFound,
            Self::Hash => true,
            Self::Folder(_) | Self::Broken(_) => false,
        }
    }
}

/// Where the plugins of a server lie.
#[derive(Clone, Debug)]
pub(crate) struct PluginStore {
    root: PathBuf,
}

/// A package on its way. Its file goes when this is dropped, wherever that
/// happens; once it was put in its place, there is none.
#[derive(Debug)]
pub(crate) struct Incoming(PathBuf);

impl Incoming {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if let Err(error) = gone(fs::remove_file(&self.0)) {
            tracing::warn!(%error, "a package that was not installed cannot be removed");
        }
    }
}

/// A removal that found nothing to remove did its work.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Says in the log what could not be tidied up in the folder of the plugins.
fn tidied(what: &str, done: io::Result<()>) {
    if let Err(error) = done {
        tracing::warn!(%error, "{what}");
    }
}

/// Reads and checks the package at `path`, which has to have this hash.
pub(crate) fn check(
    path: &Path,
    sha512: &[u8; CONTENT_HASH_LEN],
) -> Result<PluginFacts, NotThePackage> {
    Ok(PluginFacts::of(&open_package(path, sha512)?, *sha512))
}

fn open_package(path: &Path, sha512: &[u8; CONTENT_HASH_LEN]) -> Result<Package, NotThePackage> {
    let mut bytes = Vec::new();
    // One byte more than allowed, so that a longer file shows.
    fs::File::open(path)?
        .take(MAX_PLUGIN_PACKAGE_LEN as u64 + 1)
        .read_to_end(&mut bytes)?;
    if Sha512::digest(&bytes)[..] != sha512[..] {
        return Err(NotThePackage::Hash);
    }
    Ok(Package::read(&bytes)?)
}

impl PluginStore {
    /// The plugins under `root`, which is made if it is not there. The files
    /// are brought in line with what the database says: these plugins are
    /// `installed`, and of these that were `removed` files may still be there,
    /// where `true` is for a folder that stays. Gives the removed plugins
    /// whose files are gone now.
    pub fn open(
        root: &Path,
        installed: &BTreeMap<PluginId, InstalledPlugin>,
        removed: &BTreeMap<PluginId, bool>,
    ) -> (Self, Vec<PluginId>) {
        let store = Self {
            root: root.to_path_buf(),
        };
        // Another program may hold a file in there. A package that arrives
        // has a name no other had, so what is left is in nobody's way.
        let incoming = root.join(INCOMING);
        tidied(
            "a package that was on its way is still there",
            gone(fs::remove_dir_all(&incoming)),
        );
        tidied(
            "the folder for packages on their way cannot be made",
            fs::create_dir_all(&incoming),
        );
        let mut gone = Vec::new();
        for (plugin, keep_files) in removed {
            match store.remove(plugin, *keep_files) {
                Ok(()) => gone.push(plugin.clone()),
                Err(error) => {
                    tracing::warn!(%plugin, %error, "the files of a removed plugin are still there");
                }
            }
        }
        let is_known = |id: &PluginId| installed.contains_key(id) || removed.contains_key(id);
        tidied(
            "the folder of the plugins cannot be read",
            store.remove_strays(is_known),
        );
        (store, gone)
    }

    /// Reads the installed package of a plugin, which the one before may be,
    /// and leaves it alone in its place. Only that it cannot be read is an
    /// error.
    pub fn read_installed(
        &self,
        plugin: &PluginId,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<PluginFacts, NotThePackage> {
        // It was made at the start: without it no plugin is lost, but a disk
        // is not there.
        fs::read_dir(&self.root).map_err(NotThePackage::Folder)?;
        let folder = self.folder(plugin);
        let (package, before) = (folder.join(PACKAGE), folder.join(PACKAGE_BEFORE));
        let facts = match check(&package, sha512) {
            Ok(facts) => {
                tidied(
                    "the package before is still there",
                    gone(fs::remove_file(before)),
                );
                facts
            }
            Err(error) => match check(&before, sha512) {
                Ok(facts) => {
                    tidied(
                        "the package before cannot be brought back to its place",
                        fs::rename(before, package),
                    );
                    facts
                }
                Err(other) if error.is_lost() && !other.is_lost() => return Err(other),
                Err(_) => return Err(error),
            },
        };
        tidied(
            "the folder a plugin keeps things in cannot be made",
            fs::create_dir_all(folder.join(FILES)),
        );
        Ok(facts)
    }

    /// Packages the database knows nothing of: the server stopped before it
    /// was told. What a plugin kept before in such a folder stays.
    fn remove_strays(&self, is_known: impl Fn(&PluginId) -> bool) -> io::Result<()> {
        for entry in fs::read_dir(&self.root)? {
            let name = entry?.file_name();
            let plugin = name.to_str().and_then(PluginId::parse);
            if let Some(plugin) = plugin.filter(|id| !is_known(id))
                && let Err(error) = self.remove_stray(&plugin)
            {
                tracing::warn!(%plugin, %error, "a package that is not installed cannot be removed");
            }
        }
        Ok(())
    }

    fn remove_stray(&self, plugin: &PluginId) -> io::Result<()> {
        gone(fs::remove_file(self.folder(plugin).join(PACKAGE_BEFORE)))?;
        self.take_back(plugin)
    }

    /// The installed package of a plugin, wherever an update that is under way
    /// has put it.
    pub fn package(
        &self,
        plugin: &PluginId,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<Package, NotThePackage> {
        let folder = self.folder(plugin);
        open_package(&folder.join(PACKAGE), sha512)
            .or_else(|error| open_package(&folder.join(PACKAGE_BEFORE), sha512).map_err(|_| error))
    }

    /// The folder a plugin keeps things in.
    pub fn files(&self, plugin: &PluginId) -> PathBuf {
        self.folder(plugin).join(FILES)
    }

    fn folder(&self, plugin: &PluginId) -> PathBuf {
        self.root.join(OsStr::new(plugin.as_str()))
    }

    /// Where a package that arrives is written.
    pub fn incoming(&self, number: PluginNumber) -> Incoming {
        let name = format!("{:016x}.part", number.0);
        Incoming(self.root.join(INCOMING).join(name))
    }

    /// Puts a package in the place of its plugin and makes the folder of
    /// the plugin. The package that was there stays beside it, for the next
    /// start or for [`PluginStore::take_back`]; on an error it is where it was.
    pub fn place(&self, plugin: &PluginId, package: &Incoming) -> io::Result<()> {
        // On the disk before it takes a place: a machine that loses its power
        // has the package whole, or the one before.
        let bytes = fs::OpenOptions::new().write(true).open(package.path())?;
        bytes.sync_all()?;
        let folder = self.folder(plugin);
        fs::create_dir_all(folder.join(FILES))?;
        gone(fs::rename(
            folder.join(PACKAGE),
            folder.join(PACKAGE_BEFORE),
        ))?;
        let placed = fs::rename(package.path(), folder.join(PACKAGE));
        if placed.is_err()
            && let Err(error) = self.take_back(plugin)
        {
            tracing::error!(%plugin, %error, "the package before cannot be brought back");
        }
        placed
    }

    /// The package that was placed is not installed after all: the one
    /// before comes back. Without one the folder goes, unless it is one that
    /// was kept.
    pub fn take_back(&self, plugin: &PluginId) -> io::Result<()> {
        let folder = self.folder(plugin);
        let before = folder.join(PACKAGE_BEFORE);
        if before.exists() {
            return fs::rename(before, folder.join(PACKAGE));
        }
        gone(fs::remove_file(folder.join(PACKAGE)))?;
        remove_if_empty(&folder.join(FILES))?;
        remove_if_empty(&folder)
    }

    /// Removes the package of a plugin, and the folder it keeps things in
    /// unless that is to stay.
    pub fn remove(&self, plugin: &PluginId, keep_files: bool) -> io::Result<()> {
        let folder = self.folder(plugin);
        if !keep_files {
            return gone(fs::remove_dir_all(folder));
        }
        gone(fs::remove_file(folder.join(PACKAGE_BEFORE)))?;
        gone(fs::remove_file(folder.join(PACKAGE)))
    }
}

fn remove_if_empty(folder: &Path) -> io::Result<()> {
    match fs::remove_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        other => gone(other),
    }
}

#[cfg(test)]
mod tests;
