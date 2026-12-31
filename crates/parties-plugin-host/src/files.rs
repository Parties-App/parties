//! The folder of a plugin (docs/architecture/21-plugins.md, section 4.2 and
//! 4.3).
//!
//! That a path cannot leave the folder is the work of wasmtime-wasi. It has no
//! quota, so every call that writes, lengthens, makes, links or removes goes
//! through [`changes`] first, whichever version of WASI it comes from, and
//! [`ledger`] says whether there is room.

mod all;
mod changes;
mod contents;
mod errors;
mod ledger;
mod listings;
mod paths;
mod streams;
mod tree;
mod wasi2;
mod wasi3;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use wasmtime::component::HasData;
use wasmtime_wasi::filesystem::WasiFilesystemCtxView;

use crate::limits::MAX_FILES;
use crate::open::Places;

pub(crate) use all::{AllFiles, Part, Shown};
use ledger::Ledger;
pub(crate) use ledger::Quota;
pub(crate) use listings::Listings;

/// How much room the disk of the folder has left.
pub trait Disk: Send + Sync + 'static {
    /// In bytes, for whoever is no administrator.
    ///
    /// # Errors
    ///
    /// When the system does not say. No plugin writes then.
    fn free(&self, folder: &Path) -> std::io::Result<u64>;
}

/// The disk as the system describes it.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDisk;

impl Disk for SystemDisk {
    fn free(&self, folder: &Path) -> std::io::Result<u64> {
        fs4::available_space(folder)
    }
}

/// How long the files in the folder of a plugin are together, counted now: for
/// one that does not run. Takes as long as the disk does.
///
/// # Errors
///
/// When something cannot be looked at, or there is more than a plugin can have
/// made.
pub fn folder_size(folder: &Path) -> std::io::Result<u64> {
    contents::contents(folder, MAX_FILES).map(|(found, _)| found.bytes)
}

/// The books of one folder, shared by all that is open in it.
#[derive(Clone)]
pub(crate) struct Folder {
    ledger: Arc<Mutex<Ledger>>,
    places: Arc<Places>,
}

impl Folder {
    /// Counts what is in the folder, and makes it if it is not there.
    pub(crate) fn open(
        path: PathBuf,
        quota: Quota,
        all: Part,
        places: Arc<Places>,
        disk: Arc<dyn Disk>,
    ) -> std::io::Result<Self> {
        std::fs::create_dir_all(&path)?;
        let ledger = Ledger::count(path, quota, all, disk)?;
        Ok(Self {
            ledger: Arc::new(Mutex::new(ledger)),
            places,
        })
    }

    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The type wasmtime finds the implementation of `wasi:filesystem` by.
pub(crate) struct Files;

impl HasData for Files {
    type Data<'a> = FilesView<'a>;
}

/// The folder, as a call of the plugin sees it.
pub(crate) struct FilesView<'a> {
    pub(crate) wasi: WasiFilesystemCtxView<'a>,
    pub(crate) folder: &'a Folder,
    pub(crate) listings: &'a mut Listings,
}

pub(crate) use wasi2::add_to_linker as add_wasi2_to_linker;
pub(crate) use wasi3::add_to_linker as add_wasi3_to_linker;
