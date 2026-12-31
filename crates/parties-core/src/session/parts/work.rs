//! What is done for one part, as a task of its own: it is looked for where it
//! may be kept, or fetched, checked, read and kept.

use core::time::Duration;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Weak};

use parties_proto::bytes::Bytes;
use parties_proto::transfer::Download;
use parties_transport::Connection;
use tokio::sync::{Semaphore, watch};
use tokio::time::timeout;

use crate::cache::DiskCache;
use crate::cache::entry::Kind;
use crate::cache::seal::ServerKeys;
use crate::engine::SessionId;
use crate::limits::PART_SLOWEST_RATE;
use crate::parts::{Outcome, PartError, PartName, PartSlot, Unpacked};
use crate::pictures::{PictureHash, PictureStore};
use crate::platform::{PlatformServices, unix_seconds};
use crate::transfer::TransferError;
use crate::transfer::worker::{RemoteFile, StreamFailure, fetch_whole};

/// How the work on a part ended.
pub(in crate::session) enum PartEnd {
    Here(Found),
    /// It was looked for and is not kept.
    NotKept,
    /// The connection was lost.
    Lost,
    /// Nobody wants it any more.
    Stopped,
    Failed(PartError),
}

/// A part that was read.
pub(in crate::session) struct Found {
    pub part: Unpacked,
    /// The part as it came, if the disk did not take it.
    pub not_on_disk: Option<Bytes>,
}

/// Where parts are kept.
pub(super) struct Keeper {
    /// `None` for an engine that keeps nothing on disk and for a server that
    /// gave no key for it.
    pub disk: Option<(Arc<DiskCache>, Arc<ServerKeys>)>,
    pub pictures: Arc<PictureStore>,
    pub session: SessionId,
    /// Its clock. The time a part is used or kept is that of doing so: fetching
    /// it may have taken a quarter of an hour.
    pub platform: Arc<dyn PlatformServices>,
}

impl Keeper {
    /// Blocks, as does [`Self::keep`].
    fn get(&self, name: &PartName) -> Option<Bytes> {
        let now = unix_seconds(&*self.platform);
        let on_disk = self.disk.as_ref().and_then(|(disk, keys)| {
            disk.get_file(Kind::Plugin, keys, &PictureHash::new(name.sha512), now)
        });
        on_disk.or_else(|| self.pictures.parts.memory.get(self.session, &name.sha512))
    }

    /// Gives back what the disk did not take.
    fn keep(&self, name: &PartName, bytes: Bytes) -> Option<Bytes> {
        let Some((disk, keys)) = &self.disk else {
            return Some(bytes);
        };
        let hash = PictureHash::new(name.sha512);
        let now = unix_seconds(&*self.platform);
        match disk.put_file(Kind::Plugin, keys, hash, &bytes, now) {
            Ok(()) => None,
            Err(error) => {
                tracing::debug!(%error, "a part of a plugin was not kept on disk");
                Some(bytes)
            }
        }
    }
}

/// Whether somebody still wants what is being done.
pub(super) struct Wanted {
    /// The session says that it does not.
    pub stopped: watch::Receiver<bool>,
    /// Those who wait for the part. `None` for a face, which the session itself
    /// wants.
    pub waiting: Option<Arc<watch::Sender<Outcome>>>,
}

impl Wanted {
    fn is_over(&self) -> bool {
        let nobody_waits = (self.waiting.as_ref()).is_some_and(|waiting| waiting.is_closed());
        *self.stopped.borrow() || nobody_waits
    }

    async fn over(&self) {
        let mut stopped = self.stopped.clone();
        let nobody_waits = async {
            match &self.waiting {
                Some(waiting) => waiting.closed().await,
                None => core::future::pending().await,
            }
        };
        tokio::select! {
            // An error says that the session is gone.
            _ = stopped.wait_for(|stopped| *stopped) => {}
            () = nobody_waits => {}
        }
    }
}

/// What is done with a part on the disk and in memory.
pub(super) struct Reading {
    pub name: PartName,
    /// That of the assets or the code, which are in use once they are unpacked.
    /// It is gone when nobody waits for them.
    pub slot: Option<Weak<PartSlot>>,
    pub keeper: Keeper,
}

impl Reading {
    /// Reads the part that was fetched, or looks for it where it may be kept.
    /// Only one that can be read is kept. Blocks, and looks before each step
    /// whether it is still wanted.
    fn run(self, fetched: Option<Bytes>, is_wanted: impl Fn() -> bool) -> PartEnd {
        let Self { name, slot, keeper } = self;
        if !is_wanted() {
            return PartEnd::Stopped;
        }
        let is_kept = fetched.is_none();
        let Some(bytes) = fetched.or_else(|| keeper.get(&name)) else {
            return PartEnd::NotKept;
        };
        let slot = match slot.map(|slot| slot.upgrade()) {
            Some(None) => return PartEnd::Stopped,
            slot => slot.flatten(),
        };
        if !is_wanted() {
            return PartEnd::Stopped;
        }
        let part = match Unpacked::read(&name, &bytes, slot.as_ref()) {
            Ok(part) => part,
            Err(error) => return PartEnd::Failed(error),
        };
        if !is_wanted() {
            return PartEnd::Stopped;
        }
        let not_on_disk = if is_kept {
            None
        } else {
            keeper.keep(&name, bytes)
        };
        PartEnd::Here(Found { part, not_on_disk })
    }
}

pub(super) struct Work {
    pub size: u64,
    /// How long it may take to come, beside the time its length has.
    pub patience: Duration,
    /// Fetch it there; `None` to look for it where it may be kept.
    pub connection: Option<Connection>,
    pub received: Arc<AtomicU64>,
    pub wanted: Wanted,
    pub reading: Reading,
}

impl Work {
    /// Ends soon after nobody wants it, and not before all of it has ended.
    pub async fn run(self) -> (PartName, PartEnd) {
        let Self {
            size,
            patience,
            connection,
            received,
            wanted,
            reading,
        } = self;
        let name = reading.name.clone();
        let fetched = match connection {
            None => Ok(None),
            Some(connection) => {
                let most = patience + Duration::from_secs(size / PART_SLOWEST_RATE);
                let fetched = timeout(most, fetch(&connection, &name, size, &received));
                tokio::select! {
                    fetched = fetched => fetched
                        .unwrap_or(Err(PartEnd::Failed(PartError::TooSlow)))
                        .map(Some),
                    () = wanted.over() => Err(PartEnd::Stopped),
                }
            }
        };
        let end = match fetched {
            Ok(fetched) => {
                let at_once = Arc::clone(&reading.keeper.pictures.parts.work);
                let read = |is_wanted: &dyn Fn() -> bool| reading.run(fetched, is_wanted);
                blocking(at_once, wanted, read).await
            }
            Err(end) => end,
        };
        (name, end)
    }
}

async fn fetch(
    connection: &Connection,
    name: &PartName,
    size: u64,
    received: &AtomicU64,
) -> Result<Bytes, PartEnd> {
    let remote = RemoteFile {
        file: Download::PluginPart {
            plugin: name.plugin.clone(),
            sha512: name.sha512,
        },
        size,
        sha512: name.sha512,
    };
    let fetched = fetch_whole(connection, &remote, received).await;
    fetched.map_err(|failed| match failed {
        StreamFailure::Lost => PartEnd::Lost,
        StreamFailure::Failed(error) => PartEnd::Failed(failure(error)),
    })
}

/// Unpacking, sealing and the disk take their time: one of the places of the
/// engine is waited for, and then all of it, whether or not it is still wanted.
async fn blocking(
    at_once: Arc<Semaphore>,
    wanted: Wanted,
    work: impl FnOnce(&dyn Fn() -> bool) -> PartEnd + Send + 'static,
) -> PartEnd {
    let place = tokio::select! {
        place = at_once.acquire_owned() => place,
        () = wanted.over() => return PartEnd::Stopped,
    };
    // Nobody closes it.
    let Ok(place) = place else {
        return PartEnd::Stopped;
    };
    let done = tokio::task::spawn_blocking(move || {
        let _place = place;
        work(&|| !wanted.is_over())
    });
    match done.await {
        Ok(end) => end,
        Err(error) if error.is_panic() => {
            tracing::error!("reading a part of a plugin panicked");
            PartEnd::Failed(PartError::Broken)
        }
        // The runtime ends, and the session with it.
        Err(_) => PartEnd::Stopped,
    }
}

fn failure(error: TransferError) -> PartError {
    match error {
        TransferError::HashMismatch | TransferError::Overrun | TransferError::Malformed => {
            PartError::Wrong
        }
        TransferError::TimedOut => PartError::TooSlow,
        error => PartError::NotSent(error),
    }
}

#[cfg(test)]
mod tests;
