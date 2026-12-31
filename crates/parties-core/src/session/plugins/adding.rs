//! Adding a plugin from a file: what is in it, before anything is sent, and
//! then all that makes it a plugin of the party.

use std::collections::HashSet;
use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_plugin_api::{Package, PackageError};
use parties_proto::limits::MAX_PLUGIN_PACKAGE_LEN;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::PluginPackageFault;
use sha2::{Digest as _, Sha512};
use tokio::sync::Semaphore;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

use super::super::SessionHandle;
use crate::error::RequestError;
use crate::limits::TRANSFER_PROGRESS_INTERVAL;
use crate::limits::plugin_admin::{
    PLUGIN_ANNOUNCE_AGAIN, PLUGIN_ANNOUNCE_TRIES, PLUGIN_READ_TIMEOUT,
};
use crate::plugins::{AddPluginError, AddStep, PluginFile, PluginFileError};
use crate::transfer::worker::{Hashed, Token};
use crate::transfer::{TransferError, UploadSource};

/// One package is read at a time in this process: it can take 64 MiB of memory,
/// and what is unpacked of it. The thread that reads holds the place, also when
/// nobody waits for it any more.
static READING: Semaphore = Semaphore::const_new(1);

impl SessionHandle {
    /// Reads the package of a plugin, with the check the server makes, and says
    /// what a person has to know before it is added. Nothing is sent.
    ///
    /// # Errors
    ///
    /// A [`PluginFileError`].
    pub async fn read_plugin(
        &self,
        path: PathBuf,
        language: &str,
    ) -> Result<PluginFile, PluginFileError> {
        let reading = timeout(PLUGIN_READ_TIMEOUT, read_apart(path, language.to_owned()));
        let too_late = |_| Err(PluginFileError::Io(ErrorKind::TimedOut));
        let mut file = reading.await.unwrap_or_else(too_late)?;
        let list = self.list_plugins(language).await;
        let list = list.map_err(PluginFileError::List)?;
        if let Some(plugin) = list.plugins.iter().find(|one| one.info.id == file.id) {
            replaces(&mut file, plugin);
        }
        Ok(file)
    }

    /// Adds the plugin a person was shown, or updates it: sends the file,
    /// waits until the server has checked it, and approves what was shown.
    /// `on_step` is told of every step, and at most every
    /// [`TRANSFER_PROGRESS_INTERVAL`]
    /// how much was sent. The plugin is turned on by nobody.
    ///
    /// Dropping the call stops it. What the server had whole by then may be
    /// installed, and waits for approval: the list says.
    ///
    /// # Errors
    ///
    /// An [`AddPluginError`].
    pub async fn add_plugin(
        &self,
        file: &PluginFile,
        mut on_step: impl FnMut(AddStep),
    ) -> Result<(), AddPluginError> {
        let sent = Arc::new(AtomicU64::new(0));
        let source = UploadSource::Path(file.path.clone());
        let mut installing = core::pin::pin!(self.install(source, file.read, Arc::clone(&sent)));
        let mut ticks = interval(TRANSFER_PROGRESS_INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut said = None;
        let installed = loop {
            tokio::select! {
                installed = &mut installing => break installed,
                _ = ticks.tick() => {
                    let step = step_at(sent.load(Ordering::Relaxed), file.read.size);
                    if said != Some(step) {
                        said = Some(step);
                        on_step(step);
                    }
                }
            }
        };
        if installed? != file.id {
            return Err(AddPluginError::Failed(TransferError::Malformed));
        }
        on_step(AddStep::Approving);
        let approved = self.request(file.approval()).await;
        approved.map_err(|error| match error {
            RequestError::Conflict { .. } | RequestError::NotFound { .. } => {
                AddPluginError::NotWhatWasShown
            }
            RequestError::Disconnected
            | RequestError::NotConnected
            | RequestError::NoSuchSession => AddPluginError::Disconnected,
            other => AddPluginError::NotApproved(other),
        })
    }

    async fn install(
        &self,
        package: UploadSource,
        read: Hashed,
        sent: Arc<AtomicU64>,
    ) -> Result<String, AddPluginError> {
        let token = self.announce_in_turn(read).await?;
        let installed = self.send_package(package, read, token, sent).await;
        Ok(installed?)
    }

    /// Announces a package, once more a little later when another is on its
    /// way: it may be one that was stopped just now, of which the server hears
    /// on another stream than of this.
    async fn announce_in_turn(&self, read: Hashed) -> Result<Token, AddPluginError> {
        for _ in 1..PLUGIN_ANNOUNCE_TRIES {
            match self.announce_plugin(read).await {
                Err(RequestError::Conflict { .. }) => sleep(PLUGIN_ANNOUNCE_AGAIN).await,
                announced => return announced.map_err(not_announced),
            }
        }
        self.announce_plugin(read).await.map_err(not_announced)
    }
}

fn not_announced(error: RequestError) -> AddPluginError {
    // Nothing else is in the way of an announcement.
    if matches!(error, RequestError::Conflict { .. }) {
        AddPluginError::AnotherOnItsWay
    } else {
        super::refused(error).into()
    }
}

const fn step_at(sent: u64, of: u64) -> AddStep {
    if sent < of {
        AddStep::Sending { sent, of }
    } else {
        AddStep::Checking
    }
}

impl From<TransferError> for AddPluginError {
    fn from(error: TransferError) -> Self {
        match error {
            TransferError::Refused(RequestError::RefusedPackage { fault, .. }) => {
                Self::Refused { fault }
            }
            TransferError::Refused(RequestError::Conflict { .. }) => Self::StillRemoving,
            TransferError::Refused(RequestError::LimitExceeded { .. }) => Self::Full,
            TransferError::SourceChanged | TransferError::Io(_) => Self::FileChanged,
            TransferError::Disconnected => Self::Disconnected,
            other => Self::Failed(other),
        }
    }
}

/// Does it on a thread that may wait, when no other file is read.
async fn read_apart(path: PathBuf, language: String) -> Result<PluginFile, PluginFileError> {
    let place = READING.acquire().await.ok();
    let reading = tokio::task::spawn_blocking(move || {
        let _place = place;
        read(path, &language)
    });
    // The runtime is shutting down.
    let stopped = |_| Err(PluginFileError::Io(ErrorKind::Interrupted));
    reading.await.unwrap_or_else(stopped)
}

/// Reads and checks the file at `path`.
fn read(path: PathBuf, language: &str) -> Result<PluginFile, PluginFileError> {
    let bytes = bytes_of(&path).map_err(|error| PluginFileError::Io(error.kind()))?;
    let package = Package::read(&bytes).map_err(refused)?;
    let manifest = package.manifest();
    let about = &manifest.face.plugin;
    let name = package.texts().say(language, &about.name);
    Ok(PluginFile {
        id: about.id.to_string(),
        name: name.unwrap_or_default().to_owned(),
        version: about.version.to_string(),
        publisher: about.publisher.clone(),
        abilities: manifest.abilities(),
        installed: None,
        read: Hashed {
            sha512: Sha512::digest(&bytes).into(),
            size: bytes.len() as u64,
        },
        path,
    })
}

fn bytes_of(path: &Path) -> std::io::Result<Vec<u8>> {
    // A folder or a device is no package, and some of them never end.
    if !std::fs::metadata(path)?.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    // One byte more than allowed, so that a longer file shows.
    let mut file = File::open(path)?.take(MAX_PLUGIN_PACKAGE_LEN as u64 + 1);
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn refused(error: PackageError) -> PluginFileError {
    PluginFileError::Refused {
        fault: error.fault().unwrap_or(PluginPackageFault::Damaged),
        reason: error.to_string(),
    }
}

/// `file` is another package of a plugin the party has.
fn replaces(file: &mut PluginFile, plugin: &ListedPlugin) {
    file.installed = Some(plugin.info.version.clone());
    let abilities = plugin.info.abilities.iter();
    let approved: HashSet<&str> = abilities
        .filter(|ability| ability.approved)
        .map(|ability| ability.capability.as_str())
        .collect();
    for ability in &mut file.abilities {
        ability.approved = approved.contains(ability.capability.as_str());
    }
}
