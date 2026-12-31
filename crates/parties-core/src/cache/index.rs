//! What the cache on disk holds, as plain data: which files of which
//! servers, how long each is, in which order they were used, and the
//! bound.
//!
//! One index, one order and one bound for the files of all servers: what
//! was used longest ago goes first, whichever server it came from, and
//! whether or not this run has the key of that server. A file is known by
//! where it is ([`Entry`]), which is all that can be known of the files
//! of a server without its key.
//!
//! Pure: nothing here touches a file or reads a clock. The time is an
//! argument, in seconds since the Unix epoch, and what is to be deleted is
//! a return value, so every rule of the cache (the order, the bound, a
//! lowered bound, a disk that is full) is tested without a disk.
//!
//! # The order
//!
//! A file is *used* when it is read or written. Within a run the order is
//! exact: every use takes the next number of a counter. Across runs it is
//! what the files record, their time of modification, which the cache
//! sets itself ([`Index::touch`] says when): a file that was used in an
//! earlier run comes before every file used in this one, and the files of
//! earlier runs are ordered by that time.

use std::collections::BTreeMap;

use super::entry::{Entry, Kind};
use super::seal::ServerFolder;
use crate::limits::DISK_CACHE_PLUGIN_SHARE;

/// When a file was last used.
///
/// The variants are in the order of time: whatever was last used before
/// this run comes before whatever was used in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Used {
    /// Before this run, at the time its file records, in seconds since
    /// the Unix epoch.
    Earlier(u64),
    /// In this run, as the number of the use.
    Now(u64),
}

#[derive(Clone, Copy, Debug)]
struct Row {
    len: u64,
    used: Used,
    /// The time the file itself records as its last use.
    recorded: u64,
}

/// A file the folder was found to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// Where it is: the folder of its server, and its name there.
    pub entry: Entry,
    /// Its length in bytes, as it is on disk.
    pub len: u64,
    /// The time it records as its last use, in seconds since the Unix
    /// epoch.
    pub recorded: u64,
}

/// How much the cache holds of one kind, of all servers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// How many files.
    pub files: usize,
    /// How many bytes they are together, as they are on disk.
    pub bytes: u64,
}

/// How much the cache holds: pictures and the parts of plugins apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheUsage {
    /// Profile pictures and pictures of the chat.
    pub pictures: Kept,
    /// The parts of plugins. How many files a plugin is says nothing about how
    /// many plugins there are.
    pub plugins: Kept,
    /// The most bytes the cache keeps, of both together.
    pub limit: u64,
}

impl CacheUsage {
    /// How many files there are of both kinds.
    #[must_use]
    pub const fn files(&self) -> usize {
        self.pictures.files + self.plugins.files
    }

    /// How many bytes both kinds take.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.pictures.bytes + self.plugins.bytes
    }

    fn of_kind(&mut self, kind: Kind) -> &mut Kept {
        match kind {
            Kind::Picture => &mut self.pictures,
            Kind::Plugin => &mut self.plugins,
        }
    }
}

/// Why a file is not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// It is longer than the whole cache may be, or for a part of a plugin all
    /// of them together.
    TooLong,
    /// A write failed lately: the disk is given a rest.
    Resting,
}

/// The files of the cache and their order. Three bounds: the bytes of all
/// files, those of the parts of plugins among them, and how many files there
/// are.
#[derive(Debug)]
pub(crate) struct Index {
    rows: BTreeMap<Entry, Row>,
    /// What the rows are together, and the bound on their bytes.
    usage: CacheUsage,
    max_files: usize,
    /// The number of the last use.
    uses: u64,
    /// No write is tried before this time: one failed.
    resting_until: u64,
}

impl Index {
    pub(crate) fn new(limit: u64, max_files: usize) -> Self {
        Self {
            rows: BTreeMap::new(),
            usage: CacheUsage {
                limit,
                ..CacheUsage::default()
            },
            max_files: max_files.max(1),
            uses: 0,
            resting_until: 0,
        }
    }

    pub(crate) const fn usage(&self) -> CacheUsage {
        self.usage
    }

    pub(crate) fn contains(&self, entry: &Entry) -> bool {
        self.rows.contains_key(entry)
    }

    fn next_use(&mut self) -> Used {
        self.uses += 1;
        Used::Now(self.uses)
    }

    /// The most bytes the parts of plugins may have together.
    const fn plugin_limit(&self) -> u64 {
        self.usage.limit / DISK_CACHE_PLUGIN_SHARE
    }

    fn put_row(&mut self, entry: Entry, row: Row) {
        let kept = self.usage.of_kind(entry.kind);
        kept.files += 1;
        kept.bytes += row.len;
        self.rows.insert(entry, row);
    }

    /// The file that was used longest ago, of those `of` is true for, `keep`
    /// aside.
    fn oldest(&self, keep: Option<&Entry>, of: impl Fn(&Entry) -> bool) -> Option<Entry> {
        self.rows
            .iter()
            .filter(|(entry, _)| Some(*entry) != keep && of(entry))
            .min_by_key(|(_, row)| row.used)
            .map(|(entry, _)| *entry)
    }

    /// Takes files out, the one used longest ago first, until the cache
    /// has room for `more`, a file of this kind and length. `keep` is
    /// never taken. Returns what went: the caller deletes those files.
    ///
    /// Parts of plugins make room for parts of plugins first: however many
    /// come, half of the cache stays for pictures.
    fn make_room(&mut self, more: Option<(Kind, u64)>, keep: Option<&Entry>) -> Vec<Entry> {
        let mut gone = Vec::new();
        let more_files = usize::from(more.is_some());
        let more_parts = match more {
            Some((Kind::Plugin, len)) => len,
            _ => 0,
        };
        let more = more.map_or(0, |(_, len)| len);
        while self.usage.plugins.bytes.saturating_add(more_parts) > self.plugin_limit() {
            let Some(oldest) = self.oldest(keep, |entry| entry.kind == Kind::Plugin) else {
                break;
            };
            self.remove(&oldest);
            gone.push(oldest);
        }
        while self.usage.bytes().saturating_add(more) > self.usage.limit
            || self.usage.files().saturating_add(more_files) > self.max_files
        {
            let Some(oldest) = self.oldest(keep, |_| true) else {
                break;
            };
            self.remove(&oldest);
            gone.push(oldest);
        }
        gone
    }

    /// Takes in what the folder was found to hold. A file the index knows
    /// already keeps its place in the order: it was used in this run.
    /// Returns the files that are over the bounds: the caller deletes
    /// them.
    pub(crate) fn merge(&mut self, found: impl IntoIterator<Item = Found>) -> Vec<Entry> {
        for file in found {
            if self.rows.contains_key(&file.entry) {
                continue;
            }
            self.put_row(
                file.entry,
                Row {
                    len: file.len,
                    used: Used::Earlier(file.recorded),
                    recorded: file.recorded,
                },
            );
        }
        self.make_room(None, None)
    }

    /// A file was read: it is the one used last. A file the index did not
    /// know (the folder is not read yet, or somebody else wrote it) is
    /// taken in with its length on disk.
    ///
    /// Returns whether the file should record `now` as its last use: only
    /// when what it records is older than `record_after` seconds, so that
    /// a read is not a write. The index takes it as recorded.
    pub(crate) fn touch(&mut self, entry: Entry, len: u64, now: u64, record_after: u64) -> bool {
        let used = self.next_use();
        match self.rows.get_mut(&entry) {
            Some(row) => {
                row.used = used;
                let stale = now.saturating_sub(row.recorded) >= record_after;
                if stale {
                    row.recorded = now;
                }
                stale
            }
            None => {
                // What the file records is not known: a read that finds
                // it again in this run does not write, and the next run
                // reads what the file says.
                self.put_row(
                    entry,
                    Row {
                        len,
                        used,
                        recorded: now,
                    },
                );
                false
            }
        }
    }

    /// Brings the cache back within its bounds, never taking `keep`.
    /// Returns what went.
    pub(crate) fn trim(&mut self, keep: &Entry) -> Vec<Entry> {
        self.make_room(None, Some(keep))
    }

    /// Makes room for a file of `len` bytes that is about to be written.
    /// Returns the files that went for it: the caller deletes them, and
    /// then writes.
    ///
    /// # Errors
    ///
    /// [`Refused::TooLong`] for a file the cache could not hold alone, and
    /// [`Refused::Resting`] while a write that failed is not long ago;
    /// nothing went then.
    pub(crate) fn admit(
        &mut self,
        entry: &Entry,
        len: u64,
        now: u64,
    ) -> Result<Vec<Entry>, Refused> {
        if now < self.resting_until {
            return Err(Refused::Resting);
        }
        let most = match entry.kind {
            Kind::Picture => self.usage.limit,
            Kind::Plugin => self.plugin_limit(),
        };
        if len > most {
            return Err(Refused::TooLong);
        }
        // A file of this name that is replaced does not count twice.
        self.remove(entry);
        Ok(self.make_room(Some((entry.kind, len)), Some(entry)))
    }

    /// A file was written: it is the one used last, and records `now`.
    pub(crate) fn insert(&mut self, entry: Entry, len: u64, now: u64) {
        self.remove(&entry);
        let used = self.next_use();
        self.put_row(
            entry,
            Row {
                len,
                used,
                recorded: now,
            },
        );
    }

    /// A write failed: none is tried again before `until`.
    pub(crate) fn rest_until(&mut self, until: u64) {
        self.resting_until = until;
    }

    /// Forgets a file: it is gone, or it was not what its name says.
    /// Returns whether the index held it.
    pub(crate) fn remove(&mut self, entry: &Entry) -> bool {
        match self.rows.remove(entry) {
            Some(row) => {
                let kept = self.usage.of_kind(entry.kind);
                kept.files -= 1;
                kept.bytes -= row.len;
                true
            }
            None => false,
        }
    }

    /// Forgets every file of a server: its folder is removed. Returns how
    /// many files the index held of it.
    pub(crate) fn remove_server(&mut self, server: &ServerFolder) -> usize {
        let entries = self.rows.keys().filter(|entry| entry.server == *server);
        let gone: Vec<Entry> = entries.copied().collect();
        for entry in &gone {
            self.remove(entry);
        }
        gone.len()
    }

    /// Sets the bound. Returns the files that are over it now: the caller
    /// deletes them.
    pub(crate) fn set_limit(&mut self, limit: u64) -> Vec<Entry> {
        self.usage.limit = limit;
        self.make_room(None, None)
    }

    /// Forgets every file, and that a write failed.
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
        self.usage = CacheUsage {
            limit: self.usage.limit,
            ..CacheUsage::default()
        };
        self.resting_until = 0;
    }

    /// The files in the order they would go, the first one first.
    #[cfg(test)]
    pub(crate) fn order(&self) -> Vec<Entry> {
        let mut rows: Vec<(&Entry, &Row)> = self.rows.iter().collect();
        rows.sort_by_key(|(_, row)| row.used);
        rows.into_iter().map(|(entry, _)| *entry).collect()
    }
}

#[cfg(test)]
mod tests;
