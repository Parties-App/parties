//! What the host of an engine does with the cache on disk.

use std::sync::Arc;

use tokio::sync::watch;

use super::{CacheCounters, CacheUsage, DiskCache};
use crate::engine::Shared;

/// The pictures an engine keeps on disk: how much there is, and the one
/// control that empties it. From [`Engine::picture_cache`](crate::Engine::picture_cache).
///
/// The limit is a setting of the client database
/// (`parties_store::StorageSettings`); the engine reads it when it starts
/// and follows it when it changes
/// ([`Engine::with_store`](crate::Engine::with_store)).
#[derive(Clone)]
pub struct CacheControl {
    shared: Arc<Shared>,
}

impl core::fmt::Debug for CacheControl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CacheControl")
            .field("usage", &self.usage())
            .finish_non_exhaustive()
    }
}

impl CacheControl {
    pub(crate) const fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }

    fn disk(&self) -> Option<&Arc<DiskCache>> {
        self.shared.pictures.disk.as_ref()
    }

    /// How many files and bytes the cache on disk holds, and its limit.
    /// `None` for an engine that keeps nothing on disk. Never waits.
    ///
    /// Right after the start the folder is still being read, and the
    /// numbers are of what was read or written since; a host that shows
    /// them follows [`CacheControl::watch`].
    #[must_use]
    pub fn usage(&self) -> Option<CacheUsage> {
        self.disk().map(|disk| disk.usage())
    }

    /// The usage as it changes: a receiver that holds the latest.
    #[must_use]
    pub fn watch(&self) -> Option<watch::Receiver<CacheUsage>> {
        self.disk().map(|disk| disk.watch())
    }

    /// What the cache on disk did so far. All zero for an engine that
    /// keeps nothing on disk.
    #[must_use]
    pub fn counters(&self) -> CacheCounters {
        self.disk().map(|disk| disk.counters()).unwrap_or_default()
    }

    /// Empties the cache: every file on disk is removed, and the engine
    /// forgets the pictures and attachments it holds in memory, so that
    /// nothing of what was kept is handed out again. What a caller was
    /// handed before is the caller's. Whatever is asked for afterwards is
    /// fetched from its server again.
    ///
    /// Returns once the files are gone, with what the cache holds then.
    pub async fn clear(&self) -> Option<CacheUsage> {
        self.shared.pictures.forget();
        let disk = Arc::clone(self.disk()?);
        self.shared
            .runtime
            .spawn_blocking(move || {
                disk.clear();
                disk.usage()
            })
            .await
            .ok()
    }
}
