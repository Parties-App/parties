//! What the server writes down so that no plugin keeps it from starting
//! (`docs/architecture/21-plugins.md` section 4.4).
//!
//! One small file beside the folders of the plugins says
//!
//! - which package is being compiled for the first time by this version of the
//!   server, and which ones were: a server that finds the first at its start
//!   ended while it compiled;
//! - whether plugins run, and when the server ended lately without being told
//!   to while they did;
//! - what a start found in all that, until the world has turned the plugins off
//!   for it. A server that ends before then leaves it to the next one, however
//!   it ends.
//!
//! It is written whole and put in its place. What it warns of is on the disk
//! before it begins, and does not begin without that; anything else that could
//! not be written stands in the next that is. Where the file is and cannot be
//! read, nobody knows what the server has to be kept from: no plugin runs, and
//! the file is left as it is for the next start.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use parties_perm::Timestamp;
use parties_plugin_api::manifest::PluginId;
use parties_proto::limits::CONTENT_HASH_LEN;
use serde_json::{Value, json};

use super::{BETWEEN_TRIES, TRIES};
use crate::plugins::InstalledPlugin;

/// The file. Without a dot it is no name of a plugin.
const FILE: &str = "notes";
const FILE_NEW: &str = "notes-new";
/// This many ends within [`ENDS_WITHIN_MS`] turn all plugins off.
const MAX_ENDS: usize = 3;
const ENDS_WITHIN_MS: u64 = 10 * 60 * 1000;

/// A package and the version of the server that compiled it: another version
/// may bring another compiler.
type Compiled = String;

fn compiled(sha512: &[u8; CONTENT_HASH_LEN]) -> Compiled {
    let mut name = format!("{} ", env!("CARGO_PKG_VERSION"));
    for byte in sha512 {
        name.push_str(&format!("{byte:02x}"));
    }
    name
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Kept {
    preparing: Option<(PluginId, Compiled)>,
    prepared: BTreeMap<PluginId, Compiled>,
    running: bool,
    ends: Vec<u64>,
    /// What a start found, until it is settled: as [`Found`] has it, with the
    /// packages. No more of them than there are plugins.
    ended_preparing: BTreeMap<PluginId, Compiled>,
    ended_often: bool,
    /// The file says all this. Not in the file, nor is the next.
    is_written: bool,
    /// The server was told to end: nothing is written any more.
    stopping: bool,
}

/// What the file says about the ends of the server before this one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Found {
    /// It ended while it compiled these plugins, which are installed still.
    /// More than one only when an earlier start could not turn off its own.
    pub ended_preparing: BTreeSet<PluginId>,
    /// It ended again and again while plugins ran.
    pub ended_often: bool,
}

/// The file, and what stands in it.
#[derive(Debug)]
pub(super) struct Notes {
    dir: PathBuf,
    /// The file is there and could not be read: it stays as it is.
    is_unread: bool,
    kept: Mutex<Kept>,
}

impl Notes {
    /// Reads what the server before wrote, and counts its end if nobody asked
    /// for it. Nobody is served yet: it may wait for another program that has
    /// the file. One that is damaged says nothing, and is written anew.
    pub fn open(
        dir: &Path,
        installed: &BTreeMap<PluginId, InstalledPlugin>,
        now: Timestamp,
    ) -> (Self, Found) {
        let bytes = read_patiently(&dir.join(FILE));
        let is_unread = bytes.is_err();
        let mut kept = match bytes {
            Ok(None) => Kept::default(),
            Ok(Some(bytes)) => read(&bytes).unwrap_or_else(|| {
                tracing::warn!("what the server wrote down about its plugins is damaged");
                Kept::default()
            }),
            Err(error) => {
                tracing::error!(
                    %error,
                    "what the server wrote down about its plugins cannot be read: none of them \
                     runs until it can be at a start"
                );
                Kept::default()
            }
        };
        let is_installed = |plugin: &PluginId, package: &Compiled| {
            let installed = installed.get(plugin);
            installed.is_some_and(|installed| compiled(&installed.sha512) == *package)
        };
        kept.prepared
            .retain(|plugin, package| is_installed(plugin, package));
        // Also when a plugin was compiled, which is off for it: one of those
        // that ran may have ended the server all the same.
        if kept.running {
            kept.ends.push(now.0);
        }
        kept.running = false;
        kept.ends
            .retain(|end| *end <= now.0 && now.0 - end <= ENDS_WITHIN_MS);
        if kept.ends.len() >= MAX_ENDS {
            // It counts anew from here.
            kept.ends.clear();
            kept.ended_often = true;
        }
        kept.ended_often &= !installed.is_empty();
        kept.ended_preparing.extend(kept.preparing.take());
        // Another package of it, or none, is not what ended the server.
        kept.ended_preparing
            .retain(|plugin, package| is_installed(plugin, package));
        let found = Found {
            ended_preparing: kept.ended_preparing.keys().cloned().collect(),
            ended_often: kept.ended_often,
        };
        let notes = Self {
            dir: dir.to_path_buf(),
            is_unread,
            kept: Mutex::new(kept),
        };
        if let Err(error) = notes.change(|_| {}) {
            tracing::warn!(%error, "the server cannot write down anything about its plugins");
        }
        (notes, found)
    }

    /// Whether it is known what the server before wrote. If not, no plugin may
    /// run.
    pub fn were_read(&self) -> bool {
        !self.is_unread
    }

    /// What [`Found`] named is off in the database, or its owner has decided
    /// otherwise since.
    pub fn found_is_settled(&self) -> io::Result<()> {
        self.change(Kept::settle)
    }

    /// Plugins run from now on, or none does any more. None does without this.
    pub fn running(&self, running: bool) -> io::Result<()> {
        self.warn(|kept| kept.running = running)
    }

    /// The server is told to end: whatever happens from now on is no fault of
    /// a plugin. This is the last that is written: another server may have the
    /// folder by the time the compiler is through. `settled` is whether what
    /// was found is ([`Self::found_is_settled`]).
    pub fn stopping(&self, settled: bool) -> io::Result<()> {
        let mut kept = self.kept();
        if settled {
            kept.settle();
        }
        kept.running = false;
        kept.preparing = None;
        kept.stopping = true;
        self.write(&mut kept)
    }

    /// The package is about to be compiled. One that this version of the server
    /// compiled before needs no note, and neither does one on the way when the
    /// server is told to end. One without a note is not compiled.
    pub fn preparing(&self, plugin: &PluginId, sha512: &[u8; CONTENT_HASH_LEN]) -> io::Result<()> {
        let package = compiled(sha512);
        self.warn(|kept| {
            if kept.prepared.get(plugin) != Some(&package) {
                kept.preparing = Some((plugin.clone(), package));
            }
        })
    }

    /// It was compiled, or turned out to be nothing that can be.
    pub fn prepared(&self, plugin: &PluginId, sha512: &[u8; CONTENT_HASH_LEN]) -> io::Result<()> {
        self.change(|kept| {
            kept.preparing = None;
            kept.prepared.insert(plugin.clone(), compiled(sha512));
        })
    }

    /// The plugin was removed: nothing has to be known of its package. The
    /// next note goes without it.
    pub fn removed(&self, plugin: &PluginId) {
        self.kept().prepared.remove(plugin);
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes what has to be on the disk before it is so: it is not when it
    /// cannot be written.
    fn warn(&self, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        if self.is_unread {
            return Err(io::Error::other("what stands there was not read"));
        }
        let mut kept = self.kept();
        let before = kept.clone();
        let written = self.apply(&mut kept, change);
        if written.is_err() {
            *kept = before;
        }
        written
    }

    fn change(&self, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        self.apply(&mut self.kept(), change)
    }

    fn apply(&self, kept: &mut Kept, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        if kept.stopping {
            return Ok(());
        }
        let before = kept.clone();
        change(kept);
        if kept.is_written && *kept == before {
            return Ok(());
        }
        self.write(kept)
    }

    fn write(&self, kept: &mut Kept) -> io::Result<()> {
        if self.is_unread {
            return Ok(());
        }
        let written = self.replace(kept);
        kept.is_written = written.is_ok();
        written
    }

    fn replace(&self, kept: &Kept) -> io::Result<()> {
        let new = self.dir.join(FILE_NEW);
        let mut file = fs::File::create(&new)?;
        file.write_all(written(kept).to_string().as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(new, self.dir.join(FILE))
    }
}

impl Kept {
    fn settle(&mut self) {
        self.ended_preparing.clear();
        self.ended_often = false;
    }
}

/// The file, or `None` if there is none.
fn read_patiently(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut tries = 1;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) if tries == TRIES => return Err(error),
            Err(_) => tries += 1,
        }
        thread::sleep(BETWEEN_TRIES);
    }
}

fn written(kept: &Kept) -> Value {
    let package = |(plugin, package): (&PluginId, &Compiled)| json!([plugin.as_str(), package]);
    let preparing = kept.preparing.as_ref();
    json!({
        "preparing": preparing.map(|(plugin, compiled)| package((plugin, compiled))),
        "prepared": kept.prepared.iter().map(package).collect::<Vec<_>>(),
        "running": kept.running,
        "ends": kept.ends,
        "ended_preparing": kept.ended_preparing.iter().map(package).collect::<Vec<_>>(),
        "ended_often": kept.ended_often,
    })
}

fn read(bytes: &[u8]) -> Option<Kept> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let package = |value: &Value| {
        let plugin = PluginId::parse(value.get(0)?.as_str()?)?;
        Some((plugin, value.get(1)?.as_str()?.to_owned()))
    };
    let packages = |name| {
        let packages = value.get(name)?.as_array()?.iter().map(package);
        packages.collect::<Option<BTreeMap<_, _>>>()
    };
    let preparing = value.get("preparing")?;
    let ends = value.get("ends")?.as_array()?.iter().map(Value::as_u64);
    Some(Kept {
        preparing: if preparing.is_null() {
            None
        } else {
            Some(package(preparing)?)
        },
        prepared: packages("prepared")?,
        running: value.get("running")?.as_bool()?,
        ends: ends.collect::<Option<_>>()?,
        ended_preparing: packages("ended_preparing")?,
        ended_often: value.get("ended_often")?.as_bool()?,
        is_written: false,
        stopping: false,
    })
}

#[cfg(test)]
mod tests;
