//! A folder in memory, which fails where a test says so.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};

use super::super::index::Found;
use super::*;

#[derive(Default)]
pub struct Memory {
    files: Mutex<BTreeMap<Entry, (Vec<u8>, u64)>>,
    marks: Mutex<BTreeMap<ServerFolder, Vec<u8>>>,
    /// Every write fails while this is set, as on a disk that is full.
    pub full: AtomicBool,
    pub writes: AtomicU64,
    pub touches: AtomicU64,
}

impl Memory {
    pub fn files(&self) -> std::sync::MutexGuard<'_, BTreeMap<Entry, (Vec<u8>, u64)>> {
        self.files.lock().expect("the lock")
    }

    pub fn marks(&self) -> std::sync::MutexGuard<'_, BTreeMap<ServerFolder, Vec<u8>>> {
        self.marks.lock().expect("the lock")
    }

    pub fn holds(&self, entry: &Entry) -> bool {
        self.files().contains_key(entry)
    }

    pub fn sealed(&self, entry: &Entry) -> Vec<u8> {
        self.files().get(entry).expect("the file").0.clone()
    }

    pub fn recorded(&self, entry: &Entry) -> u64 {
        self.files().get(entry).expect("the file").1
    }

    /// How many files the folder of a server holds.
    pub fn of_server(&self, server: &ServerFolder) -> usize {
        self.files()
            .keys()
            .filter(|entry| entry.server == *server)
            .count()
    }

    /// A file of an earlier run: sealed with `keys`, in a folder that has
    /// their mark.
    pub fn plant(
        &self,
        keys: &ServerKeys,
        hash: &PictureHash,
        bytes: &[u8],
        recorded: u64,
    ) -> Entry {
        let entry = keys.entry(Kind::Picture, hash);
        let sealed = keys.seal(&entry, [0x5A; NONCE_LEN], bytes).expect("sealed");
        self.files().insert(entry, (sealed, recorded));
        self.marks().insert(keys.folder(), keys.check().to_vec());
        entry
    }
}

/// The folder a cache is given, and the same folder for the test to look
/// into and to break.
pub struct MemoryFolder(pub Arc<Memory>);

impl Files for MemoryFolder {
    fn scan(&self, _now: u64, _stale_after: u64, max: usize) -> io::Result<Vec<Found>> {
        Ok(self
            .0
            .files()
            .iter()
            .take(max)
            .map(|(entry, (bytes, recorded))| Found {
                entry: *entry,
                len: bytes.len() as u64,
                recorded: *recorded,
            })
            .collect())
    }

    fn read(&self, entry: &Entry, max_len: u64) -> io::Result<Vec<u8>> {
        match self.0.files().get(entry) {
            Some((bytes, _)) if bytes.len() as u64 > max_len => {
                Err(io::ErrorKind::InvalidData.into())
            }
            Some((bytes, _)) => Ok(bytes.clone()),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn write(&self, entry: &Entry, bytes: &[u8], now: u64) -> io::Result<()> {
        if self.0.full.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.0.writes.fetch_add(1, Ordering::Relaxed);
        self.0.files().insert(*entry, (bytes.to_vec(), now));
        Ok(())
    }

    fn remove(&self, entry: &Entry) -> io::Result<()> {
        self.0.files().remove(entry);
        Ok(())
    }

    fn touch(&self, entry: &Entry, now: u64) -> io::Result<()> {
        self.0.touches.fetch_add(1, Ordering::Relaxed);
        match self.0.files().get_mut(entry) {
            Some(file) => {
                file.1 = now;
                Ok(())
            }
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn mark(&self, server: &ServerFolder, _max_len: u64) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.marks().get(server).cloned())
    }

    fn set_mark(&self, server: &ServerFolder, mark: &[u8], _now: u64) -> io::Result<()> {
        if self.0.full.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.0
            .marks()
            .entry(*server)
            .or_insert_with(|| mark.to_vec());
        Ok(())
    }

    fn remove_server(&self, server: &ServerFolder) -> io::Result<()> {
        self.0.files().retain(|entry, _| entry.server != *server);
        self.0.marks().remove(server);
        Ok(())
    }

    fn clear(&self) -> io::Result<()> {
        self.0.files().clear();
        self.0.marks().clear();
        Ok(())
    }
}
