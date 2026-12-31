//! What the clients fetch of the installed plugins, each part as a file with
//! its hash for a name (`docs/architecture/21-plugins.md` section 7).
//!
//! The parts are made of the package whenever that is read, so nothing here is
//! lost with one of them: a start looks at each and writes it again when it is
//! not what it should be. Two versions that have a part in common have one file
//! for it.
//!
//! A download that has a file open reads it to its end, whether it has another
//! name by then or none. So nothing waits for a download.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use parties_plugin_api::{Part, Parts};
use parties_plugin_host::{Disk, SystemDisk};
use parties_proto::limits::CONTENT_HASH_LEN;

use super::{gone, remove_if_empty};

const PARTS: &str = "parts";
/// A part that is being written.
const HALF: &str = "half";

/// The parts of a package that was put in its place.
#[derive(Clone, Debug, Default)]
pub(crate) struct PlacedParts {
    /// The files of all of them.
    all: Vec<OsString>,
    /// The ones that were not there before.
    added: Vec<OsString>,
}

/// The parts of one plugin.
pub(super) struct PartsFolder(PathBuf);

impl PartsFolder {
    /// Those of the plugin with this folder.
    pub fn of(plugin: &Path) -> Self {
        Self(plugin.join(PARTS))
    }

    /// Where the part with this hash lies.
    pub fn part(&self, sha512: &[u8; CONTENT_HASH_LEN]) -> PathBuf {
        self.0.join(file_name(sha512))
    }

    /// Makes sure that every one of these is there and is what it should be.
    /// On an error there is none that was not there before.
    pub fn put(&self, parts: &Parts) -> io::Result<PlacedParts> {
        self.put_on(&SystemDisk, parts)
    }

    /// The same on this disk, which says how much room it has.
    pub(super) fn put_on(&self, disk: &dyn Disk, parts: &Parts) -> io::Result<PlacedParts> {
        let mut placed = PlacedParts::default();
        let written = self.write(disk, parts, &mut placed);
        if written.is_err() {
            self.take_back(&placed)?;
        }
        written.map(|()| placed)
    }

    fn write(&self, disk: &dyn Disk, parts: &Parts, placed: &mut PlacedParts) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let optional = [parts.assets.as_ref(), parts.code.as_ref()];
        for part in [Some(&parts.face)].into_iter().chain(optional).flatten() {
            let name = file_name(part.sha512());
            let path = self.0.join(&name);
            if !is_there(&path, part)? {
                if !path.exists() {
                    placed.added.push(name.clone());
                }
                // To find out by writing would take the last room from the
                // database for a moment. A disk that does not say is tried.
                let free = disk.free(&self.0);
                if free.is_ok_and(|free| free < part.bytes().len() as u64) {
                    return Err(io::ErrorKind::StorageFull.into());
                }
                let half = self.0.join(HALF);
                fs::write(&half, part.bytes())?;
                fs::rename(half, path)?;
            }
            placed.all.push(name);
        }
        Ok(())
    }

    /// The package they came with is not installed after all.
    pub fn take_back(&self, placed: &PlacedParts) -> io::Result<()> {
        for name in &placed.added {
            gone(fs::remove_file(self.0.join(name)))?;
        }
        gone(fs::remove_file(self.0.join(HALF)))
    }

    /// Only these are named by anybody any more.
    pub fn keep_only(&self, placed: &PlacedParts) -> io::Result<()> {
        for entry in fs::read_dir(&self.0)? {
            let name = entry?.file_name();
            if !placed.all.contains(&name) {
                gone(fs::remove_file(self.0.join(name)))?;
            }
        }
        Ok(())
    }

    /// Removes the folder if there is none in it.
    pub fn remove_if_empty(&self) -> io::Result<()> {
        remove_if_empty(&self.0)
    }

    /// Removes all of them.
    pub fn remove(&self) -> io::Result<()> {
        gone(fs::remove_dir_all(&self.0))
    }
}

/// Whether the file holds this part. One of another length is not read.
fn is_there(path: &Path, part: &Part) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(found) if found.is_file() && found.len() == part.bytes().len() as u64 => {
            Ok(fs::read(path)? == part.bytes())
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(_) | Err(_) => Ok(false),
    }
}

fn file_name(sha512: &[u8; CONTENT_HASH_LEN]) -> OsString {
    let mut name = String::with_capacity(sha512.len() * 2);
    for byte in sha512 {
        // A `String` takes everything.
        let _ = write!(name, "{byte:02x}");
    }
    name.into()
}
