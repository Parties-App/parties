//! What the client writes down so that no plugin ends it again and again
//! (`docs/architecture/21-plugins.md` section 4.4).
//!
//! From before a code is compiled until its last page is closed there is a file
//! that names the code and this version of Parties. Whoever wrote it holds a
//! lock on it for as long, which the system takes away when the process ends,
//! however it does. So a file nobody holds is of a client that ended, and one
//! that is held says nothing: several clients have the folder at a time.
//!
//! None of this keeps anybody from a page but a file that is found. What cannot
//! be written or read is in the log.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use super::Hash;
use crate::cache::seal::hex;
use crate::limits::MAX_PAGE_NOTES;

/// A note, and one that is not whole yet.
const WRITTEN: &str = "note";
const BEGUN: &str = "new";

/// Longer than any note is.
const MAX_NOTE_LEN: u64 = 512;

/// The folder of the notes.
pub(super) struct Notes {
    dir: PathBuf,
    version: &'static str,
    /// Those of this process. `None`: it ends, and leaves none.
    held: Mutex<Option<Vec<Weak<Note>>>>,
}

/// A note that is on the disk until this is dropped.
pub(super) struct Note {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

impl Notes {
    pub fn new(dir: PathBuf, version: &'static str) -> Self {
        Self {
            dir,
            version,
            held: Mutex::new(Some(Vec::new())),
        }
    }

    /// Writes down that this code is compiled and run. It is on the disk when
    /// this answers. `None` when it cannot be written, or when Parties ends.
    pub fn write(&self, code: &Hash) -> Option<Arc<Note>> {
        if lock(&self.held).is_none() {
            return None;
        }
        // Without the lock: a disk that does not answer holds up no end.
        let note = self.create(code);
        // Another client may look at the one that was begun before it is held.
        let note = note.or_else(|_| self.create(code)).map(Arc::new);
        let note = note.inspect_err(|error| {
            tracing::warn!(
                %error,
                "a page of a plugin opens without a note: if the plugin ends Parties, the next \
                 start will not know"
            );
        });
        let note = note.ok()?;
        let mut held = lock(&self.held);
        let Some(held) = held.as_mut() else {
            // It ended meanwhile, and the note goes with this.
            return None;
        };
        held.retain(|note| note.strong_count() > 0);
        held.push(Arc::downgrade(&note));
        Some(note)
    }

    fn create(&self, code: &Hash) -> io::Result<Note> {
        fs::create_dir_all(&self.dir)?;
        let mut number = [0; 16];
        getrandom::fill(&mut number).map_err(io::Error::other)?;
        let begun = self.dir.join(hex(&number)).with_extension(BEGUN);
        let mut open = OpenOptions::new();
        let mut file = open.write(true).create_new(true).open(&begun)?;
        // Before it has its name nobody looks for what it says, and then it is
        // held.
        let path = begun.with_extension(WRITTEN);
        let written = file
            .try_lock()
            .map_err(io::Error::from)
            .and_then(|()| file.write_all(self.text(code).as_bytes()))
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&begun, &path));
        if let Err(error) = written {
            drop(file);
            let _ = fs::remove_file(&begun);
            return Err(error);
        }
        let file = Mutex::new(Some(file));
        Ok(Note { path, file })
    }

    fn text(&self, code: &Hash) -> String {
        format!("{}\n{}\n", self.version, hex(code))
    }

    /// Whether Parties, in this version, ended while it compiled this code or
    /// had a page of it open. Notes of other versions go.
    pub fn is_found(&self, code: &Hash) -> bool {
        !self.found(code).is_empty()
    }

    /// The person wants this code all the same.
    pub fn forget(&self, code: &Hash) {
        for path in self.found(code) {
            remove(&path);
        }
    }

    fn found(&self, code: &Hash) -> Vec<PathBuf> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => {
                tracing::warn!(%error, "the notes about the pages of plugins cannot be read");
                return Vec::new();
            }
        };
        let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
        let notes = paths.filter(|path| has_extension(path, WRITTEN) || has_extension(path, BEGUN));
        let wanted = self.text(code);
        let is_wanted = |path: &PathBuf| self.is_of(path, &wanted);
        notes.take(MAX_PAGE_NOTES).filter(is_wanted).collect()
    }

    /// Whether this is the note of a client that ended, and says this. One that
    /// says nothing to this version goes, and so does one that was never whole.
    fn is_of(&self, path: &Path, wanted: &str) -> bool {
        let text = match left_behind(path) {
            Ok(Some(text)) => text,
            Ok(None) => return false,
            Err(error) => {
                tracing::warn!(%error, "a note about a page of a plugin cannot be read");
                return false;
            }
        };
        let is_ours = text.lines().next() == Some(self.version);
        if !is_ours || has_extension(path, BEGUN) {
            remove(path);
            return false;
        }
        text == wanted
    }

    /// Parties ends because somebody wants it to: whatever runs until then
    /// leaves no note, the compiler included.
    pub fn end(&self) {
        let held = lock(&self.held).take();
        for note in held.iter().flatten().filter_map(Weak::upgrade) {
            note.take_away();
        }
    }
}

/// What a note says whose client ended. `None` while its client runs, and when
/// it is gone meanwhile.
fn left_behind(path: &Path) -> io::Result<Option<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    // Shared: two clients that look at the same time both find it.
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let mut text = Vec::new();
    file.take(MAX_NOTE_LEN).read_to_end(&mut text)?;
    Ok(Some(String::from_utf8_lossy(&text).into_owned()))
}

impl Note {
    fn take_away(&self) {
        let Some(file) = lock(&self.file).take() else {
            return;
        };
        // One that cannot be removed says nothing at least.
        if let Err(error) = file.set_len(0) {
            tracing::warn!(%error, "a note about a page of a plugin cannot be emptied");
        }
        remove(&self.path);
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        self.take_away();
    }
}

fn remove(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(%error, "a note about a page of a plugin cannot be removed");
        }
        _ => {}
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|had| had == extension)
}

/// Plain data that is whole between two calls, after a panic too.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
