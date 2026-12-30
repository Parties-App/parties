//! What is in the folder of a plugin before it starts, and in a folder it
//! wants to move further in.
//!
//! Each file is asked itself. What a folder says about the files in it is not
//! enough: on NTFS it goes on giving the old size for every name of a file but
//! the one it was last written through.
//!
//! The folders are opened one inside the other, for the path of a deep one may
//! be longer than the system takes. Only those on the way are open, and there
//! are never more of them than [`MAX_FOLDER_DEPTH`] and the outermost one.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use wasmtime::component::{Resource, ResourceTable};
use wasmtime_wasi::filesystem::{Descriptor, FsPerms, WasiFilesystemCtxView};
use wasmtime_wasi::p2::bindings::filesystem::preopens::Host as _;
use wasmtime_wasi::p2::bindings::filesystem::types::{
    DescriptorFlags, DescriptorType, ErrorCode, HostDescriptor, OpenFlags, PathFlags,
};
use wasmtime_wasi::p2::{FsError, FsResult};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder};

use super::changes::{again, at_once};
use super::ledger::FileId;
use super::tree::Tree;
use crate::limits::{MAX_FOLDER_DEPTH, MAX_MOVED_ENTRIES};

type Fd = Resource<Descriptor>;

/// What was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Contents {
    /// Bytes of all files. A file with several names counts once.
    pub(super) bytes: u64,
    /// Files, folders and links, each name for itself.
    pub(super) entries: u64,
}

/// Why a folder was not counted to its end.
enum Uncounted {
    /// There are more entries than these.
    TooMany(u64),
    /// Folders lie in it deeper than they may.
    TooDeep,
    Files(FsError),
}

impl From<FsError> for Uncounted {
    fn from(error: FsError) -> Self {
        Self::Files(error)
    }
}

impl From<Uncounted> for io::Error {
    fn from(uncounted: Uncounted) -> Self {
        let reason = match uncounted {
            Uncounted::TooMany(most) => {
                format!("there are more than {most} files and folders in it")
            }
            Uncounted::TooDeep => {
                format!("folders in it lie in each other more than {MAX_FOLDER_DEPTH} deep")
            }
            Uncounted::Files(error) => match error.downcast() {
                Ok(code) => code.message().to_owned(),
                Err(error) => error.to_string(),
            },
        };
        Self::other(reason)
    }
}

/// Counts everything below a folder. Links are counted and not followed.
///
/// # Errors
///
/// When there is more than `most` or folders lie deeper than they may, which
/// no plugin can have made, or when something cannot be looked at.
pub(super) fn contents(folder: &Path, most: u64) -> io::Result<(Contents, Tree)> {
    let other = |error: wasmtime::Error| io::Error::other(error.to_string());
    let mut wasi = WasiCtxBuilder::new()
        .allow_blocking_current_thread(true)
        .preopened_dir(folder, "/", FsPerms::ReadOnly)
        .map_err(other)?
        .build();
    let mut table = ResourceTable::new();
    let mut view = view(&mut wasi, &mut table);
    let mut folders = view.get_directories().map_err(other)?;
    let (folder, _) = folders.pop().ok_or(io::ErrorKind::NotFound)?;
    Ok(count(view, folder, most, MAX_FOLDER_DEPTH)?)
}

/// Whether a folder may be put where it lies in so many others, with whatever
/// is in it.
///
/// # Errors
///
/// [`ErrorCode::NameTooLong`] when a folder would lie too deep. When there is
/// more in it than is counted for a move, [`ErrorCode::CrossDevice`]: that is
/// what tells a program to copy instead.
pub(super) fn may_lie_at(folder: Descriptor, depth: usize) -> FsResult<()> {
    let further = MAX_FOLDER_DEPTH.checked_sub(depth);
    let further = further.ok_or(ErrorCode::NameTooLong)?;
    let mut wasi = WasiCtxBuilder::new()
        .allow_blocking_current_thread(true)
        .build();
    let mut table = ResourceTable::new();
    let folder = table.push(folder)?;
    let view = view(&mut wasi, &mut table);
    match count(view, folder, MAX_MOVED_ENTRIES, further) {
        Ok(_) => Ok(()),
        Err(Uncounted::TooMany(_)) => Err(ErrorCode::CrossDevice.into()),
        Err(Uncounted::TooDeep) => Err(ErrorCode::NameTooLong.into()),
        Err(Uncounted::Files(error)) => Err(error),
    }
}

fn view<'a>(wasi: &'a mut WasiCtx, table: &'a mut ResourceTable) -> WasiFilesystemCtxView<'a> {
    WasiFilesystemCtxView {
        ctx: wasi.filesystem(),
        table,
    }
}

/// Counts what is in a folder with up to `levels` of folders in each other.
fn count(
    mut view: WasiFilesystemCtxView<'_>,
    outermost: Fd,
    most: u64,
    levels: usize,
) -> Result<(Contents, Tree), Uncounted> {
    let id = id_of(&mut view, &outermost)?;
    let mut count = Count {
        view,
        way: Vec::new(),
        several_names: HashSet::new(),
        found: Contents::default(),
        tree: Tree::new(id),
        most,
        levels,
    };
    count.enter(outermost, id)?;
    count.go_through()?;
    Ok((count.found, count.tree))
}

fn id_of(view: &mut WasiFilesystemCtxView<'_>, fd: &Fd) -> FsResult<FileId> {
    let id = at_once(view.metadata_hash(again(fd)))?;
    Ok((id.upper, id.lower))
}

/// A folder on the way to the one that is counted.
struct Level {
    folder: Fd,
    id: FileId,
    /// The folders in it that were not counted yet.
    left: Vec<String>,
}

struct Count<'a> {
    view: WasiFilesystemCtxView<'a>,
    /// From the outermost folder inwards.
    way: Vec<Level>,
    /// The files with several names of which one was counted.
    several_names: HashSet<FileId>,
    found: Contents,
    tree: Tree,
    most: u64,
    levels: usize,
}

impl Count<'_> {
    fn go_through(&mut self) -> Result<(), Uncounted> {
        while let Some(level) = self.way.last_mut() {
            if let Some(name) = level.left.pop() {
                let (within, folder) = (level.id, again(&level.folder));
                if self.way.len() > self.levels {
                    return Err(Uncounted::TooDeep);
                }
                let folder = at_once(self.view.open_at(
                    folder,
                    PathFlags::empty(),
                    name,
                    OpenFlags::DIRECTORY,
                    DescriptorFlags::READ,
                ))?;
                let id = id_of(&mut self.view, &folder)?;
                self.tree.put(id, within);
                self.enter(folder, id)?;
            } else if let Some(level) = self.way.pop() {
                let closed = HostDescriptor::drop(&mut self.view, level.folder);
                closed.map_err(FsError::trap)?;
            }
        }
        Ok(())
    }

    /// Counts what is directly in a folder.
    fn enter(&mut self, folder: Fd, id: FileId) -> Result<(), Uncounted> {
        let list = at_once(self.view.read_directory(again(&folder)))?;
        let mut left = Vec::new();
        for entry in self.view.table.delete(list).map_err(FsError::from)? {
            let entry = entry?;
            self.found.entries += 1;
            if self.found.entries > self.most {
                return Err(Uncounted::TooMany(self.most));
            }
            if entry.type_ == DescriptorType::Directory {
                left.push(entry.name);
            } else {
                self.found.bytes += self.bytes_of(&folder, entry.name)?;
            }
        }
        self.way.push(Level { folder, id, left });
        Ok(())
    }

    /// The length of a file, or nothing if it was counted by another name.
    fn bytes_of(&mut self, folder: &Fd, name: String) -> FsResult<u64> {
        let itself = PathFlags::empty();
        let stat = at_once(self.view.stat_at(again(folder), itself, name.clone()))?;
        if stat.link_count > 1 {
            let id = at_once(self.view.metadata_hash_at(again(folder), itself, name))?;
            if !self.several_names.insert((id.upper, id.lower)) {
                return Ok(0);
            }
        }
        Ok(stat.size)
    }
}

#[cfg(test)]
mod tests;
