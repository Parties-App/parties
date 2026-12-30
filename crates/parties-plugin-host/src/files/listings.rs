//! The lists of folders. A whole folder is read at once and kept for as long as
//! the list is open, in both versions of WASI: then an open list keeps nothing
//! open at the system. What the lists take is counted to what the host holds
//! for a plugin.

use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

use tokio::sync::oneshot;
use wasmtime::StoreContextMut;
use wasmtime::component::{Destination, Resource, StreamProducer, StreamResult, VecBuffer};
use wasmtime_wasi::filesystem::Descriptor;
use wasmtime_wasi::p2::bindings::filesystem::types::{
    self as older, DirectoryEntryStream, ErrorCode, HostDescriptor,
};
use wasmtime_wasi::p2::{FsError, FsResult};
use wasmtime_wasi::p3::bindings::filesystem::types as newer;

use super::FilesView;
use super::changes::{again, at_once};
use super::errors::newer_code;
use crate::limits::MAX_HELD_LEN;

/// What an entry takes beside its name.
const ENTRY_LEN: usize = 2 * size_of::<FsResult<older::DirectoryEntry>>();
/// How many entries are handed over to whoever does not say how many fit.
const AT_ONCE: usize = 32;

/// What the open lists take.
#[derive(Debug, Default)]
pub(crate) struct Listings {
    bytes: Arc<AtomicUsize>,
    /// Those of WASI 0.2 by their numbers.
    held: BTreeMap<u32, Held>,
}

/// What one list takes, for as long as this is there.
#[derive(Debug)]
pub(super) struct Held {
    all: Arc<AtomicUsize>,
    bytes: usize,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.all.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

impl Listings {
    /// Only the thread of the plugin adds to it.
    fn hold(&self, bytes: usize) -> Result<Held, ErrorCode> {
        if self.bytes.load(Ordering::Relaxed) + bytes > MAX_HELD_LEN {
            return Err(ErrorCode::InsufficientMemory);
        }
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        Ok(Held {
            all: Arc::clone(&self.bytes),
            bytes,
        })
    }

    pub(super) fn closed(&mut self, list: &Resource<DirectoryEntryStream>) {
        self.held.remove(&list.rep());
    }
}

/// A folder that was read for WASI 0.3.
pub(super) struct Listed {
    entries: std::vec::IntoIter<newer::DirectoryEntry>,
    /// What the plugin is told behind the last entry.
    end: Result<(), newer::ErrorCode>,
    held: Held,
}

impl FilesView<'_> {
    /// Reads the folder twice: once to learn what the list takes, for only
    /// the list itself can tell, and once to keep it.
    pub(super) fn list(
        &mut self,
        fd: Resource<Descriptor>,
    ) -> FsResult<Resource<DirectoryEntryStream>> {
        let measured = at_once(self.wasi.read_directory(again(&fd)))?;
        let mut bytes = 0;
        for entry in self.wasi.table.delete(measured)? {
            bytes += ENTRY_LEN + entry.map_or(0, |entry| entry.name.capacity());
        }
        let held = self.listings.hold(bytes)?;
        let list = at_once(self.wasi.read_directory(fd))?;
        self.listings.held.insert(list.rep(), held);
        Ok(list)
    }

    /// The same for WASI 0.3, where an error in between comes behind what was
    /// read before it.
    pub(super) fn list_newer(&mut self, fd: Resource<Descriptor>) -> FsResult<Listed> {
        let list = at_once(self.wasi.read_directory(fd))?;
        let (mut entries, mut bytes, mut end) = (Vec::new(), 0, Ok(()));
        for entry in self.wasi.table.delete(list)? {
            match entry {
                Ok(entry) => {
                    bytes += ENTRY_LEN + entry.name.capacity();
                    entries.push(newer::DirectoryEntry {
                        type_: newer_type(entry.type_),
                        name: entry.name,
                    });
                }
                Err(error) => {
                    end = Err(newer_code(error.downcast().map_err(FsError::trap)?));
                    break;
                }
            }
        }
        Ok(Listed {
            entries: entries.into_iter(),
            end,
            held: self.listings.hold(bytes)?,
        })
    }
}

fn newer_type(kind: older::DescriptorType) -> newer::DescriptorType {
    match kind {
        older::DescriptorType::Unknown => newer::DescriptorType::Other(None),
        older::DescriptorType::BlockDevice => newer::DescriptorType::BlockDevice,
        older::DescriptorType::CharacterDevice => newer::DescriptorType::CharacterDevice,
        older::DescriptorType::Directory => newer::DescriptorType::Directory,
        older::DescriptorType::Fifo => newer::DescriptorType::Fifo,
        older::DescriptorType::SymbolicLink => newer::DescriptorType::SymbolicLink,
        older::DescriptorType::RegularFile => newer::DescriptorType::RegularFile,
        older::DescriptorType::Socket => newer::DescriptorType::Socket,
    }
}

/// Hands a list of WASI 0.3 over.
pub(super) struct Entries {
    entries: std::vec::IntoIter<newer::DirectoryEntry>,
    end: Option<EndOfList>,
    _held: Held,
}

struct EndOfList {
    sender: oneshot::Sender<Result<(), newer::ErrorCode>>,
    told: Result<(), newer::ErrorCode>,
}

impl Entries {
    pub(super) fn new(
        listed: Listed,
        sender: oneshot::Sender<Result<(), newer::ErrorCode>>,
    ) -> Self {
        Self {
            entries: listed.entries,
            end: Some(EndOfList {
                sender,
                told: listed.end,
            }),
            _held: listed.held,
        }
    }
}

impl<D> StreamProducer<D> for Entries {
    type Item = newer::DirectoryEntry;
    type Buffer = VecBuffer<newer::DirectoryEntry>;

    fn poll_produce<'a>(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        mut store: StoreContextMut<'a, D>,
        mut destination: Destination<'a, Self::Item, Self::Buffer>,
        _: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let most = destination.remaining(&mut store).unwrap_or(AT_ONCE);
        if most > 0 {
            let next: Vec<_> = self.entries.by_ref().take(most).collect();
            destination.set_buffer(next.into());
        }
        if self.entries.len() > 0 || most == 0 {
            return Poll::Ready(Ok(StreamResult::Completed));
        }
        if let Some(end) = self.end.take() {
            // The plugin may not want to know.
            let _ = end.sender.send(end.told);
        }
        Poll::Ready(Ok(StreamResult::Dropped))
    }
}

impl Drop for Entries {
    /// Whoever reads no further is told that nothing went wrong.
    fn drop(&mut self) {
        if let Some(end) = self.end.take() {
            let _ = end.sender.send(Ok(()));
        }
    }
}
