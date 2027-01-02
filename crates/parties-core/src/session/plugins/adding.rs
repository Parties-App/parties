//! Adding a plugin: what is in a file, before anything is sent, and then all
//! that makes it a plugin of the party. One that comes with the server has no
//! file here and goes the same way ([`included`](super::included)).

use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_plugin_api::{Package, PackageError};
use parties_proto::limits::MAX_PLUGIN_PACKAGE_LEN;
use parties_proto::v2::{PluginConflict, PluginInfo, PluginPackageFault};
use sha2::{Digest as _, Sha512};
use tokio::sync::Semaphore;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

use super::super::SessionHandle;
use crate::error::RequestError;
use crate::limits::TRANSFER_PROGRESS_INTERVAL;
use crate::limits::plugin_admin::{
    PLUGIN_ANNOUNCE_AGAIN, PLUGIN_ANNOUNCE_TRIES, PLUGIN_READ_TIMEOUT,
};
use crate::plugins::{AddPluginError, AddStep, InstalledPlugin, PluginFile, PluginFileError};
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
        let spoken = language.to_owned();
        let mut file = in_time(move || read(path, &spoken)).await?;
        let listed = self.listed(&file.id, language).await;
        let listed = listed.map_err(PluginFileError::List)?;
        file.replaces(listed.as_ref().map(InstalledPlugin::from));
        Ok(file)
    }

    /// What the party has of a plugin now.
    async fn listed(&self, id: &str, language: &str) -> Result<Option<PluginInfo>, RequestError> {
        let plugins = self.list_plugins(language).await?.plugins.into_iter();
        let mut infos = plugins.map(|plugin| plugin.info);
        Ok(infos.find(|info| info.id == id))
    }

    /// Adds the plugin a person was shown, or updates it: sends the file, or asks
    /// for what comes with the server, waits until the server has checked it, and
    /// approves what was shown. `on_step` is told of every step, and at most
    /// every [`TRANSFER_PROGRESS_INTERVAL`] how much was sent. This does not turn
    /// on a plugin that is new.
    ///
    /// What the party has of the plugin has to be what it had when the file was
    /// read: a person was asked about that. If it is not, nothing is sent
    /// ([`AddPluginError::PartyChanged`]). But when it is this very package that
    /// came meanwhile, as after an answer that was lost, and that person has
    /// answered all there is to ask of it, it is only approved.
    ///
    /// Dropping the call stops it. What the server had whole by then, or was
    /// asked to take of its own, may be installed, and from
    /// [`AddStep::Approving`] on it may be approved as well: the list says.
    ///
    /// # Errors
    ///
    /// An [`AddPluginError`].
    pub async fn add_plugin(
        &self,
        file: &PluginFile,
        mut on_step: impl FnMut(AddStep),
    ) -> Result<(), AddPluginError> {
        match &file.path {
            Some(path) => self.install_file(path, file, &mut on_step).await?,
            None => {
                on_step(AddStep::Checking);
                self.install_included(file).await?;
            }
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

    /// Sends the file, and says how much of it went.
    async fn install_file(
        &self,
        path: &Path,
        file: &PluginFile,
        on_step: &mut impl FnMut(AddStep),
    ) -> Result<(), AddPluginError> {
        let sent = Arc::new(AtomicU64::new(0));
        let source = UploadSource::Path(path.to_path_buf());
        let mut installing = core::pin::pin!(self.install(source, file, Arc::clone(&sent)));
        let mut ticks = interval(TRANSFER_PROGRESS_INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut said = None;
        let installed = loop {
            tokio::select! {
                installed = &mut installing => break installed,
                _ = ticks.tick() => {
                    let step = step_at(sent.load(Ordering::Relaxed), file.size);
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
        Ok(())
    }

    /// Whether the party has this very package already, and nothing is left but
    /// to approve it. If not, it has what the person was shown.
    pub(super) async fn has_arrived(&self, file: &PluginFile) -> Result<bool, AddPluginError> {
        // Nothing that depends on the language is looked at.
        let listed = self.listed(&file.id, "en").await;
        let listed = listed.map_err(super::refused)?;
        if listed.as_ref().map(InstalledPlugin::from) == file.installed {
            return Ok(false);
        }
        match listed.is_some_and(|now| file.has_arrived(&now)) {
            true => Ok(true),
            false => Err(AddPluginError::PartyChanged),
        }
    }

    async fn install(
        &self,
        package: UploadSource,
        file: &PluginFile,
        sent: Arc<AtomicU64>,
    ) -> Result<String, AddPluginError> {
        let read = file.read();
        let token = in_turn(|| self.announce_plugin(read), is_another_on_its_way).await;
        let token = token.map_err(not_announced)?;
        // Asked after the announcement: whatever arrived before it is in the
        // list, and another package that is announced after it takes its place,
        // so that the server does not know the token any more.
        if self.has_arrived(file).await? {
            return Ok(file.id.clone());
        }
        let installed = self.send_package(package, read, token, sent).await;
        installed.map_err(not_taken)
    }
}

/// Asks for the place a package has while it is on its way, once more a little
/// later when another has it: that may be one that was stopped just now, of
/// which the server hears on another stream than of this. `waits` says whether an
/// error is that.
pub(super) async fn in_turn<T, Asked: Future<Output = Result<T, RequestError>>>(
    ask: impl Fn() -> Asked,
    waits: fn(&RequestError) -> bool,
) -> Result<T, RequestError> {
    for _ in 1..PLUGIN_ANNOUNCE_TRIES {
        match ask().await {
            Err(error) if waits(&error) => sleep(PLUGIN_ANNOUNCE_AGAIN).await,
            answered => return answered,
        }
    }
    ask().await
}

/// The server says in so many words that another package is on its way.
pub(super) const fn is_said_to_wait(error: &RequestError) -> bool {
    use PluginConflict::AnotherOnItsWay;
    matches!(
        error,
        RequestError::PluginConflict {
            conflict: AnotherOnItsWay,
            ..
        }
    )
}

/// As [`is_said_to_wait`], of an announcement: a server that says no more has
/// nothing else in the way.
fn is_another_on_its_way(error: &RequestError) -> bool {
    is_said_to_wait(error) || matches!(error, RequestError::Conflict { .. })
}

fn not_announced(error: RequestError) -> AddPluginError {
    if is_another_on_its_way(&error) {
        AddPluginError::AnotherOnItsWay
    } else {
        super::refused(error).into()
    }
}

/// Of a package that was announced. What the server does not find is then its
/// token.
fn not_taken(error: TransferError) -> AddPluginError {
    if matches!(error, TransferError::Refused(RequestError::NotFound { .. })) {
        AddPluginError::AnotherOnItsWay
    } else {
        error.into()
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
            TransferError::Refused(RequestError::PluginConflict { conflict, .. }) => match conflict
            {
                PluginConflict::PackageChanged => Self::FileChanged,
                PluginConflict::PartyChanged => Self::PartyChanged,
                PluginConflict::StillRemoving => Self::StillRemoving,
                PluginConflict::AnotherOnItsWay => Self::AnotherOnItsWay,
                PluginConflict::Unspecified => Self::Failed(error),
            },
            TransferError::Refused(RequestError::RefusedPackage { fault, .. }) => {
                Self::Refused { fault }
            }
            // A server that says no more has nothing else in the way.
            TransferError::Refused(RequestError::Conflict { .. }) => Self::StillRemoving,
            TransferError::Refused(RequestError::LimitExceeded { .. }) => Self::Full,
            TransferError::SourceChanged | TransferError::Io(_) => Self::FileChanged,
            TransferError::Disconnected => Self::Disconnected,
            other => Self::Failed(other),
        }
    }
}

/// Reads a file on a thread that may wait, when no other one is read, and gives
/// up after [`PLUGIN_READ_TIMEOUT`].
async fn in_time<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, PluginFileError> + Send + 'static,
) -> Result<T, PluginFileError> {
    let reading = async {
        let place = READING.acquire().await.ok();
        let reading = tokio::task::spawn_blocking(move || {
            let _place = place;
            read()
        });
        // The runtime is shutting down.
        let stopped = |_| Err(PluginFileError::Io(ErrorKind::Interrupted));
        reading.await.unwrap_or_else(stopped)
    };
    let too_late = |_| Err(PluginFileError::Io(ErrorKind::TimedOut));
    timeout(PLUGIN_READ_TIMEOUT, reading)
        .await
        .unwrap_or_else(too_late)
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
        sha512: Sha512::digest(&bytes).into(),
        size: bytes.len() as u64,
        path: Some(path),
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use core::time::Duration;

    use tokio::task::JoinHandle;
    use tokio::time::Instant;

    use super::*;

    type Reading = JoinHandle<Result<u32, PluginFileError>>;

    /// Reads a file that gives a number once the test says so. The channel says
    /// when a thread began with it.
    fn slow_file(number: u32) -> (Reading, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (begins, begun) = mpsc::channel();
        let (go_on, may) = mpsc::channel();
        let reading = tokio::spawn(in_time(move || {
            begins.send(()).expect("the test listens");
            may.recv().expect("the test says so");
            Ok(number)
        }));
        (reading, begun, go_on)
    }

    /// Lets everything run that does not wait for time or for a thread.
    async fn settle() {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    /// The clock stands still but where the test moves it, for a thread is busy
    /// all the while. The one place is of the whole program, so this is one
    /// test.
    #[tokio::test(start_paused = true)]
    async fn one_file_is_read_at_a_time_and_none_is_waited_for_longer_than_a_minute() {
        let begin = Instant::now();
        let too_late = Ok(Err(PluginFileError::Io(ErrorKind::TimedOut)));
        let (hung, begun, let_go) = slow_file(1);
        settle().await;
        begun.recv().expect("it is read at once");
        let (second, second_begun, _second) = slow_file(2);
        settle().await;
        tokio::time::advance(PLUGIN_READ_TIMEOUT - Duration::from_millis(1)).await;
        settle().await;
        assert!(!hung.is_finished() && !second.is_finished());
        tokio::time::advance(Duration::from_millis(1)).await;
        settle().await;
        assert!(hung.is_finished() && second.is_finished());
        assert_eq!(hung.await.map_err(drop), too_late.clone());
        assert_eq!(second.await.map_err(drop), too_late);
        assert_eq!(begin.elapsed(), PLUGIN_READ_TIMEOUT);
        assert!(second_begun.try_recv().is_err(), "another one was read");

        // The thread that hangs keeps the place, though nobody waits for it.
        let (third, third_begun, third_goes_on) = slow_file(3);
        settle().await;
        assert!(third_begun.try_recv().is_err(), "two are read at a time");
        let_go.send(()).expect("it still hangs");
        third_goes_on.send(()).expect("it is not given up");
        assert_eq!(third.await.expect("no panic"), Ok(3));
    }
}
