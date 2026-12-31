//! What the client writes down so that no plugin ends it again and again
//! (`docs/architecture/21-plugins.md` section 4.4).
//!
//! From before a code is compiled until its last page is closed there is a file
//! that names the code and this version of Parties, and says once a page of it
//! runs that one did. Whoever wrote it holds a lock on it for as long, which the
//! system takes away when the process ends, however it does. So a file nobody
//! holds is of a client that ended, and one that is held says nothing: several
//! clients have the folder at a time.
//!
//! None of this keeps anybody from a page but a file that is found. What cannot
//! be written or read is in the log.
//!
//! All of this waits for the disk, so none of it is done where somebody else
//! would wait with it ([`Disk`]).

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::Hash;
use super::disk::Disk;
use crate::cache::seal::hex;
use crate::limits::MAX_PAGE_NOTES;
use crate::plugin_page::CodeStage;

/// A note, and one that is not whole yet.
const WRITTEN: &str = "note";
const BEGUN: &str = "new";

/// What a note says at its end once a page of the code runs.
const OPEN: &str = "open\n";

/// Longer than any note is.
const MAX_NOTE_LEN: u64 = 512;

/// The folder of the notes.
pub(super) struct Notes {
    dir: PathBuf,
    version: &'static str,
    disk: Disk,
    /// Those of this process. `None`: it ends, and leaves none.
    held: Mutex<Option<Vec<Arc<Held>>>>,
}

/// A note that is on the disk until this is dropped, or [taken
/// away](Self::take_away) before.
pub(super) struct Note {
    held: Arc<Held>,
    disk: Disk,
}

/// The file of a note, for whoever takes it away first.
pub(super) struct Held {
    path: PathBuf,
    /// `None` once it is taken away.
    file: Mutex<Option<Written>>,
}

struct Written {
    file: File,
    /// It was written that a page runs, or tried.
    says_open: bool,
}

impl Notes {
    pub fn new(dir: PathBuf, version: &'static str, disk: Disk) -> Self {
        Self {
            dir,
            version,
            disk,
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
            // It ended meanwhile, and nobody else will take this one away.
            note.take_away();
            return None;
        };
        // What is about to be taken away has somebody who does it.
        held.retain(|held| Arc::strong_count(held) > 1);
        held.push(Arc::clone(&note.held));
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
        // A loss of power could leave it without its name otherwise. It is there
        // for every other end all the same.
        if let Err(error) = sync(&self.dir) {
            tracing::warn!(%error, "the folder of the notes about the pages cannot be synced");
        }
        let says_open = false;
        let file = Mutex::new(Some(Written { file, says_open }));
        Ok(Note {
            held: Arc::new(Held { path, file }),
            disk: self.disk.clone(),
        })
    }

    fn text(&self, code: &Hash) -> String {
        format!("{}\n", self.head(code))
    }

    /// What every note about this code begins with that a client of this version
    /// wrote.
    fn head(&self, code: &Hash) -> String {
        format!("{}\n{}", self.version, hex(code))
    }

    /// What Parties, in this version, did with this code when it ended; the
    /// latter of the two when it ended more than once. `None`: it never did.
    /// Notes of other versions go.
    pub fn find(&self, code: &Hash) -> Option<CodeStage> {
        let found = self.found(code);
        found.into_iter().map(|(_, stage)| stage).max()
    }

    /// The person wants this code all the same.
    pub fn forget(&self, code: &Hash) {
        for (path, _) in self.found(code) {
            remove(&path);
        }
    }

    fn found(&self, code: &Hash) -> Vec<(PathBuf, CodeStage)> {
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
        let wanted = self.head(code);
        let of_code = |path: PathBuf| {
            let stage = self.stage_in(&path, &wanted)?;
            Some((path, stage))
        };
        notes.take(MAX_PAGE_NOTES).filter_map(of_code).collect()
    }

    /// What this note says, if it is of a client that ended, and of the code it
    /// begins with this for. One that says nothing to this version goes, and so
    /// does one that was never whole.
    fn stage_in(&self, path: &Path, wanted: &str) -> Option<CodeStage> {
        let text = match left_behind(path) {
            Ok(Some(text)) => text,
            Ok(None) => return None,
            Err(error) => {
                tracing::warn!(%error, "a note about a page of a plugin cannot be read");
                return None;
            }
        };
        let is_ours = text.lines().next() == Some(self.version);
        if !is_ours || has_extension(path, BEGUN) {
            remove(path);
            return None;
        }
        // Whatever the end of the client or the disk made of the rest, it had
        // this code.
        let rest = text.strip_prefix(wanted)?;
        let says = rest.strip_prefix('\n').unwrap_or_default();
        Some(if says.starts_with(OPEN) {
            CodeStage::Open
        } else {
            CodeStage::GettingReady
        })
    }

    /// Parties ends because somebody wants it to: whatever runs until then
    /// leaves no note, the compiler included. Those there are, for whoever takes
    /// them away.
    pub fn end(&self) -> Vec<Arc<Held>> {
        lock(&self.held).take().unwrap_or_default()
    }
}

/// Has the names in this folder on the disk. Windows has no such thing to ask
/// for.
fn sync(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    let _ = folder;
    Ok(())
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
    /// A page of the code runs from here on. It is written once,
    /// however often it is said.
    pub fn opens(&self) {
        let mut written = lock(&self.held.file);
        let Some(written) = written.as_mut().filter(|written| !written.says_open) else {
            return;
        };
        written.says_open = true;
        let file = &mut written.file;
        let said = file.write_all(OPEN.as_bytes());
        if let Err(error) = said.and_then(|()| file.sync_all()) {
            tracing::warn!(%error, "a note does not say that a page of a plugin is open");
        }
    }

    pub fn take_away(&self) {
        self.held.take_away();
    }
}

impl Drop for Note {
    /// Whoever has it last may be the compiler or a thread that others need.
    fn drop(&mut self) {
        let held = Arc::clone(&self.held);
        // Somebody may have done it, or be at it.
        let is_away = held.file.try_lock().is_ok_and(|file| file.is_none());
        if !is_away {
            self.disk.later(move || held.take_away());
        }
    }
}

impl Held {
    pub fn take_away(&self) {
        let Some(written) = lock(&self.file).take() else {
            return;
        };
        // One that cannot be removed says nothing at least.
        if let Err(error) = written.file.set_len(0) {
            tracing::warn!(%error, "a note about a page of a plugin cannot be emptied");
        }
        remove(&self.path);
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
pub(super) mod tests;
