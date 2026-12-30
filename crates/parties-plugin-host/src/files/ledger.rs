//! What is in the folder of a plugin, and whether more fits.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Weak};

use super::contents::contents;
use super::tree::Tree;
use super::{Disk, Part};

/// What the folder of a plugin may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Quota {
    /// Bytes of all files.
    pub(crate) bytes: u64,
    /// Files, folders and links.
    pub(crate) entries: u64,
}

/// What tells one file from another, whatever its names are.
pub(crate) type FileId = (u64, u64);

/// A file the plugin has open.
struct Open {
    id: FileId,
    file: Weak<File>,
}

/// A file without a name. Its bytes stay on the disk for as long as it is
/// open.
struct Nameless {
    id: FileId,
    bytes: u64,
}

/// The books of one folder.
///
/// They hold because nobody but the plugin writes there, and because a plugin
/// does one thing with its files at a time.
pub(crate) struct Ledger {
    folder: PathBuf,
    quota: Quota,
    /// Those of files with a name.
    bytes: u64,
    entries: u64,
    pub(super) tree: Tree,
    open: Vec<Open>,
    nameless: Vec<Nameless>,
    all: Part,
    disk: Arc<dyn Disk>,
}

impl Ledger {
    /// Counts what is there. Links are counted and not followed.
    pub(crate) fn count(
        folder: PathBuf,
        quota: Quota,
        all: Part,
        disk: Arc<dyn Disk>,
    ) -> io::Result<Self> {
        let (found, tree) = contents(&folder, quota.entries)?;
        let mut ledger = Self {
            folder,
            quota,
            bytes: found.bytes,
            entries: found.entries,
            tree,
            open: Vec::new(),
            nameless: Vec::new(),
            all,
            disk,
        };
        ledger.balance();
        Ok(ledger)
    }

    /// Takes the room for a change before it is made: for files that grow by
    /// so much, for so many bytes that are written, and for so many new
    /// entries. It holds until the next [`Self::balance`].
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::StorageFull`] when there is not enough.
    pub(crate) fn promise(&mut self, growth: u64, written: u64, entries: u64) -> io::Result<()> {
        if growth == 0 && written == 0 && entries == 0 {
            return Ok(());
        }
        self.balance();
        let fits = |used: u64, more: u64, limit: u64| {
            more == 0 || used.checked_add(more).is_some_and(|after| after <= limit)
        };
        let has_room = fits(self.used(), growth, self.quota.bytes)
            && fits(self.entries, entries, self.quota.entries);
        if !has_room {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let (disk, folder) = (&self.disk, &self.folder);
        self.all.promise(growth, written, || disk.free(folder))
    }

    /// Something was made.
    pub(crate) fn entry_made(&mut self, bytes: u64) {
        self.entries += 1;
        self.bytes += bytes;
        self.balance();
    }

    /// Something lost a name. `last` is a file that lost its last one, with
    /// its size.
    pub(crate) fn entry_gone(&mut self, last: Option<(FileId, u64)>) {
        self.entries = self.entries.saturating_sub(1);
        if let Some((id, bytes)) = last {
            self.bytes = self.bytes.saturating_sub(bytes);
            self.nameless.push(Nameless { id, bytes });
        }
        self.balance();
    }

    /// A file with a name has another size now.
    pub(crate) fn replaced(&mut self, before: u64, after: u64) {
        self.bytes = self.bytes.saturating_sub(before).saturating_add(after);
        self.balance();
    }

    /// An open file changed its size.
    pub(crate) fn resized(&mut self, file: &Arc<File>, before: u64, after: u64) {
        let id = self.open.iter().find(|open| is(&open.file, file));
        let id = id.map(|open| open.id);
        let nameless = self.nameless.iter_mut();
        let nameless = nameless
            .into_iter()
            .find(|nameless| Some(nameless.id) == id);
        let bytes = nameless.map_or(&mut self.bytes, |nameless| &mut nameless.bytes);
        *bytes = bytes.saturating_sub(before).saturating_add(after);
        self.balance();
    }

    /// The plugin has this file open.
    pub(crate) fn opened(&mut self, id: FileId, file: &Arc<File>) {
        self.open.retain(|open| open.file.strong_count() > 0);
        let file = Arc::downgrade(file);
        self.open.push(Open { id, file });
    }

    /// Bytes on the disk.
    pub(crate) fn used(&self) -> u64 {
        let nameless = self.nameless.iter().map(|nameless| nameless.bytes);
        self.bytes.saturating_add(nameless.sum())
    }

    /// Lets go of files nobody has open any more, and tells the books of all
    /// plugins what this one uses. What was promised and did not come about
    /// goes back.
    pub(crate) fn balance(&mut self) {
        let open = &self.open;
        self.nameless.retain(|nameless| {
            let mut handles = open.iter().filter(|open| open.id == nameless.id);
            handles.any(|open| open.file.strong_count() > 0)
        });
        let used = self.used();
        self.all.settle(used);
    }
}

fn is(open: &Weak<File>, file: &Arc<File>) -> bool {
    std::ptr::eq(open.as_ptr(), Arc::as_ptr(file))
}

#[cfg(test)]
mod tests;
