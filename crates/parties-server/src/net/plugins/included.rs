//! The folder of the plugins that come with the server
//! (`docs/architecture/21-plugins.md` section 6.2).
//!
//! It is read once, after the start, one file at a time and each with the check
//! a package has that was sent. Only what the packages say is kept. To add one
//! its file is read again and copied to `incoming/`, if it is still the one that
//! was listed; the folder itself is never written to.
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | [`MAX_ENTRIES`] of the folder are looked at | The others are left out, and the log says so |
//! | [`MAX_PLUGINS_INCLUDED`] packages are read, in the order of their names | As above |
//! | [`MAX_PLUGIN_PACKAGE_LEN`] bytes a file | It is left out |

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parties_plugin_api::manifest::PluginId;
use parties_plugin_api::{Package, PackageError};
use parties_proto::limits::{CONTENT_HASH_LEN, MAX_PLUGIN_PACKAGE_LEN, MAX_PLUGINS_INCLUDED};
use parties_proto::v2::{self, PluginConflict};
use sha2::{Digest as _, Sha512};
use tokio::sync::mpsc;

use super::store::PluginStore;
use super::{Command, HostAction, Shared, failed, install, on_disk, refused};
use crate::outcome::{IncludedInstall, Outcome};
use crate::plugins::{IncludedPlugin, PluginFacts};
use crate::world::PluginTicket;

/// How many entries of the folder are looked at.
const MAX_ENTRIES: usize = 1024;

/// What a package is called in the folder.
const EXTENSION: &str = "pplug";

/// The folder with the plugins that come with the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncludedFolder {
    /// Where it is.
    pub dir: PathBuf,
    /// The operator named it: then it is worth a word when it is not there.
    pub is_named: bool,
}

/// Why a file in the folder is not offered.
#[derive(Debug, thiserror::Error)]
pub enum NotIncluded {
    /// It is a link, a folder or a device.
    #[error("it is no plain file")]
    NotAFile,
    /// It is longer than a package may be.
    #[error("it has more than {MAX_PLUGIN_PACKAGE_LEN} bytes")]
    TooLarge,
    /// It cannot be read.
    #[error("it cannot be read: {0}")]
    Read(#[from] io::Error),
    /// It is no package this server takes.
    #[error(transparent)]
    Broken(#[from] PackageError),
    /// Another file has the same plugin in a version that is not older.
    #[error("{} has the same plugin, and its version counts", .0.display())]
    Doubled(PathBuf),
}

/// What is in the folder.
#[derive(Debug, Default)]
pub struct Found {
    /// What the server can offer: no two of one plugin.
    pub plugins: Vec<IncludedPlugin>,
    /// The packages it does not offer, and why.
    pub left_out: Vec<(PathBuf, NotIncluded)>,
    /// There is more in the folder than is looked at.
    pub has_more: bool,
}

impl Found {
    /// Takes the next file. Of two with one plugin the newer version counts, and
    /// of the same version the one that was read first.
    fn take(&mut self, file: PathBuf, read: Result<IncludedPlugin, NotIncluded>) {
        let plugin = match read {
            Ok(plugin) => plugin,
            Err(why) => return self.left_out.push((file, why)),
        };
        let same = |one: &&mut IncludedPlugin| one.facts.id == plugin.facts.id;
        let Some(before) = self.plugins.iter_mut().find(same) else {
            return self.plugins.push(plugin);
        };
        let goes = if plugin.is_newer_than(before) {
            core::mem::replace(before, plugin)
        } else {
            plugin
        };
        let why = NotIncluded::Doubled(before.file.clone());
        self.left_out.push((goes.file, why));
    }

    fn log(&self, dir: &Path) {
        for (file, why) in &self.left_out {
            tracing::warn!(?file, error = %why, "a plugin that comes with the server is not offered");
        }
        if self.has_more {
            tracing::warn!(
                ?dir,
                "the folder of the plugins that come with the server has more in it than is looked at: \
                 {MAX_ENTRIES} entries and {MAX_PLUGINS_INCLUDED} packages"
            );
        }
    }
}

/// Reads the whole folder, for the command that checks the configuration.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn look_into(dir: &Path) -> io::Result<Found> {
    let (files, has_more) = packages_in(dir)?;
    let mut found = Found {
        has_more,
        ..Found::default()
    };
    for file in files {
        let read = read_package(&file);
        found.take(file, read);
    }
    Ok(found)
}

/// The files to read, in the order of their names, and whether there are more.
fn packages_in(dir: &Path) -> io::Result<(Vec<PathBuf>, bool)> {
    let mut entries = fs::read_dir(dir)?;
    let mut files = Vec::new();
    for entry in entries.by_ref().take(MAX_ENTRIES) {
        let file = entry?.path();
        if file
            .extension()
            .is_some_and(|extension| extension == EXTENSION)
        {
            files.push(file);
        }
    }
    let has_more = entries.next().is_some() || files.len() > MAX_PLUGINS_INCLUDED;
    files.sort_unstable();
    files.truncate(MAX_PLUGINS_INCLUDED);
    Ok((files, has_more))
}

fn read_package(file: &Path) -> Result<IncludedPlugin, NotIncluded> {
    let bytes = bytes_of(file)?;
    let package = Package::read(&bytes)?;
    Ok(IncludedPlugin {
        facts: PluginFacts::of(&package, Sha512::digest(&bytes).into()),
        size: bytes.len() as u64,
        file: file.to_path_buf(),
    })
}

/// What is in a file that may have been put there by anybody: a pipe or a
/// device is not opened, for it may never end, and a link is not followed.
fn bytes_of(path: &Path) -> Result<Vec<u8>, NotIncluded> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(NotIncluded::NotAFile);
    }
    let file = File::open(path)?;
    // What was opened, which may be something else by now.
    let about = file.metadata()?;
    if !about.is_file() {
        return Err(NotIncluded::NotAFile);
    }
    let most = MAX_PLUGIN_PACKAGE_LEN as u64;
    if about.len() > most {
        return Err(NotIncluded::TooLarge);
    }
    let mut bytes = Vec::new();
    // One byte more than allowed, so that a file that grows shows.
    file.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PLUGIN_PACKAGE_LEN {
        return Err(NotIncluded::TooLarge);
    }
    Ok(bytes)
}

/// Reads the folder and tells the world what can be added. Whatever is wrong
/// with the folder is told in the log, and then there is nothing.
pub(super) async fn read(world: &mpsc::Sender<Command>, folder: IncludedFolder) {
    let found = found_in(world, &folder).await.unwrap_or_default();
    let act: HostAction = Box::new(move |world, _| {
        world.included_plugins_read(found.plugins);
        Outcome::default()
    });
    // A world that has ended offers nothing.
    let _ = world.send(Command::Host { act }).await;
}

async fn found_in(world: &mpsc::Sender<Command>, folder: &IncludedFolder) -> Option<Found> {
    let dir = folder.dir.clone();
    let (files, has_more) = match on_disk(move || packages_in(&dir)).await? {
        Ok(listed) => listed,
        Err(error) if error.kind() == ErrorKind::NotFound && !folder.is_named => return None,
        Err(error) => {
            tracing::warn!(
                dir = ?folder.dir,
                %error,
                "the folder of the plugins that come with the server cannot be read: none of them is offered"
            );
            return None;
        }
    };
    let mut found = Found {
        has_more,
        ..Found::default()
    };
    // One file at a time, so that a server that ends waits for no more than one.
    for file in files {
        if world.is_closed() {
            return None;
        }
        let path = file.clone();
        let read = on_disk(move || read_package(&path)).await;
        let stopped = || Err(io::Error::other("it stopped half way").into());
        found.take(file, read.unwrap_or_else(stopped));
    }
    found.log(&folder.dir);
    Some(found)
}

/// Installs those the world names, one after the other, and answers.
pub(super) async fn keep_installing(
    shared: Arc<Shared>,
    store: PluginStore,
    mut asked: mpsc::Receiver<IncludedInstall>,
) {
    while let Some(asked) = asked.recv().await {
        let IncludedInstall {
            ticket,
            plugin,
            file,
            session,
            request_id,
        } = asked;
        // A task of its own, as for a package that was sent: a server that
        // stops now leaves nothing half done, and one that fails is answered.
        let installing = add(Arc::clone(&shared), store.clone(), ticket, file);
        let installed = tokio::spawn(installing).await;
        let installed = installed.unwrap_or_else(|_| Err(failed())).map(drop);
        let act: HostAction = Box::new(move |world, now| {
            world.included_plugin_installed((session, request_id), &plugin, installed, now)
        });
        // A world that has ended answers nobody.
        let _ = shared.world.send(Command::Host { act }).await;
    }
}

async fn add(
    shared: Arc<Shared>,
    store: PluginStore,
    ticket: PluginTicket,
    file: PathBuf,
) -> Result<PluginId, v2::Status> {
    let incoming = store.incoming(ticket.number);
    let (from, to, sha512) = (file.clone(), incoming.path().to_path_buf(), ticket.sha512);
    let copied = on_disk(move || copy(&from, &to, &sha512)).await;
    copied
        .ok_or_else(failed)?
        .map_err(|error| not_copied(&file, &error))?;
    install(shared, store, ticket, incoming).await
}

/// Why a package was not copied from the folder.
#[derive(Debug, thiserror::Error)]
enum NotCopied {
    #[error("it is not the package it was")]
    Changed,
    #[error(transparent)]
    Unread(#[from] NotIncluded),
    #[error("it cannot be written: {0}")]
    Write(#[source] io::Error),
}

fn copy(from: &Path, to: &Path, sha512: &[u8; CONTENT_HASH_LEN]) -> Result<(), NotCopied> {
    let bytes = bytes_of(from)?;
    if Sha512::digest(&bytes)[..] != sha512[..] {
        return Err(NotCopied::Changed);
    }
    fs::write(to, bytes).map_err(NotCopied::Write)
}

fn not_copied(file: &Path, error: &NotCopied) -> v2::Status {
    tracing::warn!(?file, %error, "a plugin that comes with the server is not installed");
    let has_changed = match error {
        NotCopied::Changed | NotCopied::Unread(NotIncluded::NotAFile | NotIncluded::TooLarge) => {
            true
        }
        NotCopied::Unread(NotIncluded::Read(error)) => error.kind() == ErrorKind::NotFound,
        NotCopied::Unread(_) | NotCopied::Write(_) => false,
    };
    if !has_changed {
        return failed();
    }
    v2::Status {
        plugin_conflict: PluginConflict::PackageChanged.into(),
        ..refused(
            v2::StatusCode::Conflict,
            "the server comes with another package of this plugin by now, or with none",
        )
    }
}

#[cfg(test)]
mod tests;
