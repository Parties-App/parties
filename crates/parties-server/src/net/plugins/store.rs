//! The packages and folders of plugins on disk
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! ```text
//! plugins/
//!   app.parties.music/
//!     package.pplug     the package that is installed
//!     package.old       the one before, until the next start or update
//!     parts/            what the clients fetch of it (`parts`)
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

mod parts;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_plugin_api::manifest::PluginId;
use parties_plugin_api::{Package, PackageError, Parts};
use parties_plugin_host::folder_size;
use parties_proto::limits::{CONTENT_HASH_LEN, MAX_PLUGIN_PACKAGE_LEN};
use sha2::{Digest, Sha512};

use self::parts::PartsFolder;
pub(crate) use self::parts::PlacedParts;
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
    /// Whoever changes what lies in the folder of a plugin has this: the parts
    /// of a package are written again beside whatever is done with it.
    changing: Arc<Mutex<()>>,
}

/// An installed package that was read.
#[derive(Debug)]
pub(crate) struct ReadPackage {
    pub facts: PluginFacts,
    /// The clients can fetch its parts. If not, [`PluginStore::mend`] is to be
    /// tried.
    pub has_parts: bool,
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

/// What a package says, and what the clients fetch of it.
#[derive(Debug)]
pub(crate) struct CheckedPackage {
    pub facts: PluginFacts,
    pub parts: Parts,
}

/// Reads and checks the package at `path`, which has to have this hash.
pub(crate) fn check(
    path: &Path,
    sha512: &[u8; CONTENT_HASH_LEN],
) -> Result<CheckedPackage, NotThePackage> {
    let package = open_package(path, sha512)?;
    Ok(CheckedPackage {
        facts: PluginFacts::of(&package, *sha512),
        parts: package.parts().clone(),
    })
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
            changing: Arc::default(),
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

    fn changing(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the installed package of a plugin, which the one before may be,
    /// and leaves it alone in its place, with its parts. Only that it cannot be
    /// read is an error.
    pub fn read_installed(
        &self,
        plugin: &PluginId,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<ReadPackage, NotThePackage> {
        let _changing = self.changing();
        // It was made at the start: without it no plugin is lost, but a disk
        // is not there.
        fs::read_dir(&self.root).map_err(NotThePackage::Folder)?;
        let folder = self.folder(plugin);
        let (package, before) = (folder.join(PACKAGE), folder.join(PACKAGE_BEFORE));
        let CheckedPackage { facts, parts } = match check(&package, sha512) {
            Ok(checked) => {
                tidied(
                    "the package before is still there",
                    gone(fs::remove_file(before)),
                );
                checked
            }
            Err(error) => match check(&before, sha512) {
                Ok(checked) => {
                    tidied(
                        "the package before cannot be brought back to its place",
                        fs::rename(before, package),
                    );
                    checked
                }
                Err(other) if error.is_lost() && !other.is_lost() => return Err(other),
                Err(_) => return Err(error),
            },
        };
        tidied(
            "the folder a plugin keeps things in cannot be made",
            fs::create_dir_all(folder.join(FILES)),
        );
        let folder = PartsFolder::of(&folder);
        let has_parts = match folder.put(&parts) {
            Ok(put) => {
                tidied(
                    "parts of a version before are still there",
                    folder.keep_only(&put),
                );
                true
            }
            Err(error) => {
                tracing::error!(%plugin, %error, "the parts of a plugin cannot be written: clients do not get them");
                false
            }
        };
        Ok(ReadPackage { facts, has_parts })
    }

    /// Writes the parts of the installed package, which could not be before.
    /// Another package in its place is an error: an update is under way.
    pub fn mend(
        &self,
        plugin: &PluginId,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<(), NotThePackage> {
        let _changing = self.changing();
        let folder = self.folder(plugin);
        let package = open_package(&folder.join(PACKAGE), sha512)?;
        PartsFolder::of(&folder).put(package.parts())?;
        Ok(())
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
        let _changing = self.changing();
        gone(fs::remove_file(self.folder(plugin).join(PACKAGE_BEFORE)))?;
        self.bring_back(plugin, &PlacedParts::default())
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

    /// Where a part of an installed plugin lies.
    pub fn part(&self, plugin: &PluginId, sha512: &[u8; CONTENT_HASH_LEN]) -> PathBuf {
        PartsFolder::of(&self.folder(plugin)).part(sha512)
    }

    /// How long the files in the folder of a plugin are together. `None`: they
    /// cannot be counted, and the log says why.
    pub fn count_files(&self, plugin: &PluginId) -> Option<u64> {
        match folder_size(&self.files(plugin)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(0),
            Err(error) => {
                tracing::warn!(%plugin, %error, "the files of a plugin cannot be counted");
                None
            }
            Ok(size) => Some(size),
        }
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

    /// Puts a package in the place of its plugin, with its parts, and makes the
    /// folder of the plugin. The package that was there stays beside it, for
    /// the next start or for [`PluginStore::take_back`], and so do its parts
    /// until [`PluginStore::replaced`]; on an error all is where it was.
    pub fn place(
        &self,
        plugin: &PluginId,
        package: &Incoming,
        parts: &Parts,
    ) -> io::Result<PlacedParts> {
        // On the disk before it takes a place: a machine that loses its power
        // has the package whole, or the one before.
        let bytes = fs::OpenOptions::new().write(true).open(package.path())?;
        bytes.sync_all()?;
        let _changing = self.changing();
        let folder = self.folder(plugin);
        let put = make_room(&folder, parts).inspect_err(|_| {
            if !folder.join(PACKAGE).exists() {
                tidied(
                    "the folder of a plugin that was not installed is still there",
                    remove_what_is_empty(&folder),
                );
            }
        })?;
        let placed = fs::rename(package.path(), folder.join(PACKAGE));
        if placed.is_err()
            && let Err(error) = self.bring_back(plugin, &put)
        {
            tracing::error!(%plugin, %error, "the package before cannot be brought back");
        }
        placed.map(|()| put)
    }

    /// The package that was placed is installed: only its parts stay.
    pub fn replaced(&self, plugin: &PluginId, placed: &PlacedParts) -> io::Result<()> {
        let _changing = self.changing();
        PartsFolder::of(&self.folder(plugin)).keep_only(placed)
    }

    /// The package that was placed is not installed after all: the one
    /// before comes back. Without one the folder goes, unless it is one that
    /// was kept.
    pub fn take_back(&self, plugin: &PluginId, placed: &PlacedParts) -> io::Result<()> {
        let _changing = self.changing();
        self.bring_back(plugin, placed)
    }

    fn bring_back(&self, plugin: &PluginId, placed: &PlacedParts) -> io::Result<()> {
        let folder = self.folder(plugin);
        let before = folder.join(PACKAGE_BEFORE);
        let parts = PartsFolder::of(&folder);
        if before.exists() {
            fs::rename(before, folder.join(PACKAGE))?;
            return parts.take_back(placed);
        }
        gone(fs::remove_file(folder.join(PACKAGE)))?;
        parts.remove()?;
        remove_what_is_empty(&folder)
    }

    /// Removes the package of a plugin and its parts, and the folder it keeps
    /// things in unless that is to stay.
    pub fn remove(&self, plugin: &PluginId, keep_files: bool) -> io::Result<()> {
        let _changing = self.changing();
        let folder = self.folder(plugin);
        if !keep_files {
            return gone(fs::remove_dir_all(folder));
        }
        gone(fs::remove_file(folder.join(PACKAGE_BEFORE)))?;
        gone(fs::remove_file(folder.join(PACKAGE)))?;
        PartsFolder::of(&folder).remove()
    }
}

/// Writes the parts of a package that is to come into this folder, and sets the
/// one before aside. On an error neither has happened, and the folders may be
/// there.
fn make_room(folder: &Path, parts: &Parts) -> io::Result<PlacedParts> {
    fs::create_dir_all(folder.join(FILES))?;
    let kept = PartsFolder::of(folder);
    let put = kept.put(parts)?;
    let aside = fs::rename(folder.join(PACKAGE), folder.join(PACKAGE_BEFORE));
    if let Err(error) = gone(aside) {
        kept.take_back(&put)?;
        return Err(error);
    }
    Ok(put)
}

/// The folder of a plugin without a package, as far as nothing is in it.
fn remove_what_is_empty(folder: &Path) -> io::Result<()> {
    PartsFolder::of(folder).remove_if_empty()?;
    remove_if_empty(&folder.join(FILES))?;
    remove_if_empty(folder)
}

fn remove_if_empty(folder: &Path) -> io::Result<()> {
    match fs::remove_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        other => gone(other),
    }
}

#[cfg(test)]
mod tests;
