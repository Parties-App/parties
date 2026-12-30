//! Every call that changes the folder: what it needs is asked of the books
//! before it, and what came of it is written into them after it.
//!
//! wasmtime-wasi does the work, on this thread and at once
//! (`allow_blocking_current_thread`), so nothing happens between the two.

use std::fs::File;
use std::io;
use std::sync::Arc;

use futures_util::FutureExt;
use wasmtime::component::Resource;
use wasmtime_wasi::filesystem::Descriptor;
use wasmtime_wasi::p2::bindings::filesystem::types::{
    DescriptorFlags, DescriptorType, ErrorCode, HostDescriptor, OpenFlags, PathFlags,
};
use wasmtime_wasi::p2::{FsError, FsResult};

use super::contents::may_lie_at;
use super::errors::refused;
use super::ledger::FileId;
use super::{FilesView, Folder, paths};
use crate::limits::MAX_FOLDER_DEPTH;

type Fd = Resource<Descriptor>;

/// Where bytes go.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    At(u64),
    End,
}

/// What is found at a path.
struct Found {
    id: FileId,
    is_folder: bool,
    names: u64,
    bytes: u64,
}

impl Found {
    /// The file, if this name is its last.
    fn last(&self) -> Option<(FileId, u64)> {
        (!self.is_folder && self.names <= 1).then_some((self.id, self.bytes))
    }
}

/// Whether something may be at a path after a change. Only that there is no
/// entry says that nothing is: what cannot be looked at is counted.
fn may_be_there(look: &FsResult<Option<Found>>) -> bool {
    !matches!(look, Ok(None))
}

/// How many bytes are at a path after a change, or this many when that cannot
/// be seen.
fn bytes_of(look: FsResult<Option<Found>>, unseen: u64) -> u64 {
    look.ok().flatten().map_or(unseen, |found| found.bytes)
}

/// The answer of a call that never waits.
pub(super) fn at_once<T>(call: impl Future<Output = FsResult<T>>) -> FsResult<T> {
    let answer = call.now_or_never();
    answer.unwrap_or_else(|| {
        Err(FsError::trap(wasmtime::Error::msg(
            "a file has to be waited for",
        )))
    })
}

/// The same descriptor for another call.
pub(super) fn again(fd: &Fd) -> Fd {
    Resource::new_borrow(fd.rep())
}

impl Folder {
    /// Writes to a file if what it grows by fits, and answers how much was
    /// written.
    pub(super) fn write(&self, file: &Arc<File>, bytes: &[u8], place: Place) -> io::Result<usize> {
        let mut ledger = self.ledger();
        let before = file.metadata()?.len();
        let start = match place {
            Place::At(offset) => offset,
            Place::End => before,
        };
        let end = start.checked_add(bytes.len() as u64);
        let end = end.ok_or(io::ErrorKind::InvalidInput)?;
        // Some systems fill the gap before what is written.
        let growth = end.saturating_sub(before);
        ledger.promise(growth, growth.max(bytes.len() as u64), 0)?;
        let written = write_at(file, bytes, start);
        let after = file.metadata().map(|metadata| metadata.len());
        ledger.resized(file, before, after.unwrap_or(end.max(before)));
        written
    }
}

impl FilesView<'_> {
    pub(super) fn file(&self, fd: &Fd) -> FsResult<Arc<File>> {
        match self.wasi.table.get(fd)? {
            Descriptor::File(file) if file.perms.write_not_permitted() => {
                Err(ErrorCode::NotPermitted.into())
            }
            Descriptor::File(file) => Ok(Arc::clone(&file.file)),
            Descriptor::Dir(_) => Err(ErrorCode::BadDescriptor.into()),
        }
    }

    /// Folders lie in each other only so deep.
    pub(super) fn make_folder(&mut self, fd: Fd, path: String) -> FsResult<()> {
        paths::check(&path)?;
        let within = self.folder_of(&fd, &path)?;
        if self.depth_in(within)? > MAX_FOLDER_DEPTH {
            return Err(ErrorCode::NameTooLong.into());
        }
        self.with_room(0, 1, |files| {
            at_once(files.wasi.create_directory_at(again(&fd), path.clone()))?;
            files.folder.ledger().entry_made(0);
            if let Some(made) = files.look(&fd, PathFlags::empty(), &path)? {
                files.folder.ledger().tree.put(made.id, within);
            }
            Ok(())
        })
    }

    /// The folder in which a path names something new.
    fn folder_of(&mut self, fd: &Fd, path: &str) -> FsResult<FileId> {
        let folder = paths::parent(path)?;
        let id = if folder.is_empty() {
            at_once(self.wasi.metadata_hash(again(fd)))
        } else {
            let (follow, folder) = (PathFlags::SYMLINK_FOLLOW, folder.to_owned());
            at_once(self.wasi.metadata_hash_at(again(fd), follow, folder))
        }?;
        Ok((id.upper, id.lower))
    }

    /// In how many folders something lies that is put into this one. The
    /// plugin made that folder or it was there at the start; another one is
    /// not for it.
    fn depth_in(&self, folder: FileId) -> FsResult<usize> {
        let depth = self.folder.ledger().tree.depth(folder);
        Ok(depth.ok_or(ErrorCode::NotPermitted)? + 1)
    }

    pub(super) fn make_link(&mut self, fd: Fd, target: String, path: String) -> FsResult<()> {
        paths::check(&target)?;
        paths::check(&path)?;
        let len = target.len() as u64;
        self.with_room(len, 1, |files| {
            at_once(files.wasi.symlink_at(again(&fd), target, path.clone()))?;
            let made = files.look(&fd, PathFlags::empty(), &path);
            files.folder.ledger().entry_made(bytes_of(made, len));
            Ok(())
        })
    }

    /// Gives a file another name.
    pub(super) fn add_name(
        &mut self,
        fd: Fd,
        flags: PathFlags,
        path: String,
        new_fd: Fd,
        new_path: String,
    ) -> FsResult<()> {
        paths::check(&path)?;
        paths::check(&new_path)?;
        self.with_room(0, 1, |files| {
            at_once(files.wasi.link_at(fd, flags, path, new_fd, new_path))?;
            files.folder.ledger().entry_made(0);
            Ok(())
        })
    }

    pub(super) fn open(
        &mut self,
        fd: Fd,
        follow: PathFlags,
        path: String,
        how: OpenFlags,
        flags: DescriptorFlags,
    ) -> FsResult<Fd> {
        paths::check(&path)?;
        // Some systems make the file first and then see that it is no folder.
        if how.contains(OpenFlags::CREATE) && paths::is_of_folder(&path) {
            return Err(ErrorCode::IsDirectory.into());
        }
        let changes = how.intersects(OpenFlags::CREATE | OpenFlags::TRUNCATE);
        let before = if changes {
            self.look(&fd, follow, &path)?
        } else {
            None
        };
        let makes = how.contains(OpenFlags::CREATE) && before.is_none();
        let opened = self.with_room(0, u64::from(makes), |files| {
            let places = Arc::clone(&files.folder.places);
            let opened = places.open(|| {
                let call = files
                    .wasi
                    .open_at(again(&fd), follow, path.clone(), how, flags);
                let opened = at_once(call)?;
                let file = match files.wasi.table.get(&opened)? {
                    Descriptor::File(file) => Arc::clone(&file.file),
                    Descriptor::Dir(folder) => Arc::clone(&folder.dir),
                };
                Ok::<_, FsError>((opened, file))
            });
            // WASI has no word for too many open files.
            let opened = opened.unwrap_or_else(|| Err(ErrorCode::InsufficientMemory.into()));
            if changes {
                let after = files.look(&fd, follow, &path);
                let mut ledger = files.folder.ledger();
                match before {
                    None if opened.is_ok() || may_be_there(&after) => {
                        ledger.entry_made(bytes_of(after, 0));
                    }
                    None => {}
                    Some(before) => {
                        ledger.replaced(before.bytes, bytes_of(after, before.bytes));
                    }
                }
            }
            opened
        })?;
        if let Ok(file) = self.file(&opened) {
            let id = at_once(self.wasi.metadata_hash(again(&opened)))?;
            self.folder.ledger().opened((id.upper, id.lower), &file);
        }
        Ok(opened)
    }

    pub(super) fn resize(&mut self, fd: Fd, bytes: u64) -> FsResult<()> {
        let file = self.file(&fd)?;
        let len = |file: &File| file.metadata().map(|metadata| metadata.len());
        let before = len(&file)?;
        self.with_room(bytes.saturating_sub(before), 0, |files| {
            let done = at_once(files.wasi.set_size(fd, bytes));
            let after = len(&file).unwrap_or(bytes.max(before));
            files.folder.ledger().resized(&file, before, after);
            done
        })
    }

    pub(super) fn remove_file(&mut self, fd: Fd, path: String) -> FsResult<()> {
        paths::check(&path)?;
        let found = self.look(&fd, PathFlags::empty(), &path)?;
        at_once(self.wasi.unlink_file_at(fd, path))?;
        let last = found.and_then(|found| found.last());
        self.folder.ledger().entry_gone(last);
        Ok(())
    }

    pub(super) fn remove_folder(&mut self, fd: Fd, path: String) -> FsResult<()> {
        paths::check(&path)?;
        let found = self.look(&fd, PathFlags::empty(), &path)?;
        at_once(self.wasi.remove_directory_at(fd, path))?;
        let mut ledger = self.folder.ledger();
        if let Some(found) = found {
            ledger.tree.gone(found.id);
        }
        ledger.entry_gone(None);
        Ok(())
    }

    /// Moves something, and removes what had the new name.
    pub(super) fn rename(
        &mut self,
        fd: Fd,
        path: String,
        new_fd: Fd,
        new_path: String,
    ) -> FsResult<()> {
        paths::check(&path)?;
        paths::check(&new_path)?;
        let moved = self.look(&fd, PathFlags::empty(), &path)?;
        let within = match &moved {
            Some(moved) if moved.is_folder => {
                let within = self.folder_of(&new_fd, &new_path)?;
                self.check_depth(&fd, &path, moved.id, within)?;
                Some((moved.id, within))
            }
            _ => None,
        };
        let target = self.look(&new_fd, PathFlags::empty(), &new_path)?;
        let there = again(&new_fd);
        let done = self
            .wasi
            .rename_at(again(&fd), path.clone(), there, new_path.clone());
        at_once(done)?;
        if let Some(target) = target {
            // Two names of one file stay both, and so does the one name in two
            // spellings where the system sees no difference between them.
            // Anything else that had the new name is gone.
            let is_itself = moved.is_some_and(|moved| moved.id == target.id);
            if !is_itself || !may_be_there(&self.look(&fd, PathFlags::empty(), &path)) {
                let mut ledger = self.folder.ledger();
                ledger.tree.gone(target.id);
                ledger.entry_gone(target.last());
            }
        }
        if let Some((moved, within)) = within {
            self.folder.ledger().tree.put(moved, within);
        }
        Ok(())
    }

    /// Refuses to move a folder further in than it and what is in it may lie.
    /// Where it does not go further in, nothing has to be counted.
    fn check_depth(&mut self, fd: &Fd, path: &str, moved: FileId, within: FileId) -> FsResult<()> {
        let depth = self.depth_in(within)?;
        let before = self.folder.ledger().tree.depth(moved);
        if before.is_some_and(|before| depth <= before) {
            return Ok(());
        }
        let opened = at_once(self.wasi.open_at(
            again(fd),
            PathFlags::empty(),
            path.to_owned(),
            OpenFlags::DIRECTORY,
            DescriptorFlags::READ,
        ))?;
        may_lie_at(self.wasi.table.delete(opened)?, depth)
    }

    /// Makes a change that lengthens files and makes entries, if there is room
    /// for it. Whatever comes of it, the books are right afterwards.
    fn with_room<T>(
        &mut self,
        bytes: u64,
        entries: u64,
        change: impl FnOnce(&mut Self) -> FsResult<T>,
    ) -> FsResult<T> {
        let room = self.folder.ledger().promise(bytes, bytes, entries);
        room.map_err(|error| refused(&error))?;
        let changed = change(self);
        self.folder.ledger().balance();
        changed
    }

    fn look(&mut self, fd: &Fd, follow: PathFlags, path: &str) -> FsResult<Option<Found>> {
        let stat = at_once(self.wasi.stat_at(again(fd), follow, path.to_owned()));
        let stat = match stat.map_err(FsError::downcast) {
            Ok(stat) => stat,
            Err(Ok(ErrorCode::NoEntry)) => return Ok(None),
            Err(Ok(code)) => return Err(code.into()),
            Err(Err(trap)) => return Err(FsError::trap(trap)),
        };
        let path = path.to_owned();
        let id = at_once(self.wasi.metadata_hash_at(again(fd), follow, path))?;
        let is_folder = stat.type_ == DescriptorType::Directory;
        Ok(Some(Found {
            id: (id.upper, id.lower),
            is_folder,
            names: stat.link_count,
            bytes: if is_folder { 0 } else { stat.size },
        }))
    }
}

#[cfg(unix)]
fn write_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::write_at(file, bytes, offset)
}

#[cfg(windows)]
fn write_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_write(file, bytes, offset)
}

#[cfg(unix)]
pub(super) fn read_at(file: &File, bytes: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, bytes, offset)
}

#[cfg(windows)]
pub(super) fn read_at(file: &File, bytes: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, bytes, offset)
}

#[cfg(test)]
mod tests;
