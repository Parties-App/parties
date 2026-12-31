//! What an engine keeps on disk beside its database.

use std::path::PathBuf;
use std::sync::Arc;

use parties_store::Store;
use tokio::runtime::Handle;

use crate::cache::{DiskCache, mib};
use crate::platform::{PlatformServices, unix_seconds};

/// The pictures on disk: limited to what the client database says. The folder
/// is read on the blocking pool; until then the cache answers file by file.
pub(super) fn picture_cache(
    dir: PathBuf,
    store: &Store,
    platform: &dyn PlatformServices,
    runtime: &Handle,
) -> Arc<DiskCache> {
    let limit = store.storage_settings().unwrap_or_else(|error| {
        tracing::warn!(%error, "the storage settings could not be read");
        Default::default()
    });
    let disk = Arc::new(DiskCache::in_folder(dir, mib(limit.picture_cache_mib)));
    let now = unix_seconds(platform);
    let opened = Arc::clone(&disk);
    drop(runtime.spawn_blocking(move || opened.open(now)));
    disk
}
