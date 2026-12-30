//! How many files and folders the plugins have open. The server may
//! have only so many, and whoever took them all would leave the others none.

use std::collections::BTreeMap;
use std::fs::File;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::limits::{KEPT_OPEN_FILES, MAX_OPEN_FILES};

/// What all plugins that run have open.
#[derive(Debug)]
pub(crate) struct AllOpen {
    limit: usize,
    plugins: Mutex<Plugins>,
}

#[derive(Debug, Default)]
struct Plugins {
    /// The number the next one gets.
    next: u64,
    open: BTreeMap<u64, Vec<Opened>>,
}

/// A place that is taken: by a file for as long as anything holds it, be it a
/// descriptor or a stream, or by one that is being opened.
#[derive(Debug)]
enum Opened {
    Being,
    Is(Weak<File>),
}

impl Opened {
    fn holds(&self) -> bool {
        match self {
            Self::Being => true,
            Self::Is(file) => file.strong_count() > 0,
        }
    }
}

impl Plugins {
    /// The places taken by all of them, each with those that are kept for it.
    fn taken(&mut self) -> usize {
        let mut taken = 0;
        for open in self.open.values_mut() {
            open.retain(Opened::holds);
            taken += open.len().max(KEPT_OPEN_FILES);
        }
        taken
    }
}

impl AllOpen {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            plugins: Mutex::default(),
        }
    }

    /// The places of another plugin, if as many as are kept for each are left.
    pub(crate) fn places(self: &Arc<Self>) -> Option<Places> {
        let mut plugins = self.lock();
        if plugins.taken() + KEPT_OPEN_FILES > self.limit {
            return None;
        }
        let plugin = plugins.next;
        plugins.next += 1;
        plugins.open.insert(plugin, Vec::new());
        Some(Places {
            all: Arc::clone(self),
            plugin,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Plugins> {
        self.plugins.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The places of one plugin. They go back when this is dropped.
#[derive(Debug)]
pub(crate) struct Places {
    all: Arc<AllOpen>,
    plugin: u64,
}

impl Places {
    /// Takes a place for a file, opens it, and keeps the place for as long as
    /// it is open. Without a place it answers nothing.
    pub(super) fn open<T, E>(
        &self,
        open: impl FnOnce() -> Result<(T, Arc<File>), E>,
    ) -> Option<Result<T, E>> {
        if !self.take() {
            return None;
        }
        // Nobody waits for the system while others wait for the lock.
        let opened = open();
        let mut plugins = self.all.lock();
        let own = plugins.open.entry(self.plugin).or_default();
        own.retain(|place| matches!(place, Opened::Is(_)));
        Some(opened.map(|(answer, file)| {
            own.push(Opened::Is(Arc::downgrade(&file)));
            answer
        }))
    }

    fn take(&self) -> bool {
        let mut plugins = self.all.lock();
        let taken = plugins.taken();
        let own = plugins.open.entry(self.plugin).or_default();
        let is_kept = own.len() < KEPT_OPEN_FILES;
        let is_left = own.len() < MAX_OPEN_FILES && taken < self.all.limit;
        if is_kept || is_left {
            own.push(Opened::Being);
        }
        is_kept || is_left
    }
}

impl Drop for Places {
    fn drop(&mut self) {
        self.all.lock().open.remove(&self.plugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens up to so many, and answers what is open.
    fn open(places: &Places, most: usize) -> Vec<Arc<File>> {
        let mut files = Vec::new();
        for _ in 0..most {
            let opened = places.open(|| {
                let file = Arc::new(tempfile::tempfile()?);
                Ok::<_, std::io::Error>((Arc::clone(&file), file))
            });
            match opened {
                Some(file) => files.push(file.expect("a file")),
                None => break,
            }
        }
        files
    }

    #[test]
    fn a_plugin_has_only_so_many_open() {
        let places = Arc::new(AllOpen::new(1000)).places().expect("room");
        let mut files = open(&places, MAX_OPEN_FILES + 1);
        assert_eq!(files.len(), MAX_OPEN_FILES);
        // For as long as anything holds it.
        let also = files.pop();
        files.extend(also.clone());
        files.pop();
        assert!(open(&places, 1).is_empty());
        drop(also);
        assert_eq!(open(&places, 2).len(), 1);
    }

    #[test]
    fn what_could_not_be_opened_takes_no_place() {
        let places = Arc::new(AllOpen::new(1000)).places().expect("room");
        for _ in 0..=MAX_OPEN_FILES {
            let failed = places.open(|| Err::<((), Arc<File>), _>(()));
            assert_eq!(failed, Some(Err(())));
        }
    }

    #[test]
    fn some_places_are_kept_for_each() {
        const SHARED: usize = 5;
        let all = Arc::new(AllOpen::new(2 * KEPT_OPEN_FILES + SHARED));
        let (first, second) = (all.places(), all.places());
        let (first, second) = (first.expect("room"), second.expect("room"));
        assert!(all.places().is_none());
        let files = open(&first, MAX_OPEN_FILES);
        assert_eq!(files.len(), KEPT_OPEN_FILES + SHARED);
        assert_eq!(open(&second, MAX_OPEN_FILES).len(), KEPT_OPEN_FILES);
        drop((files, first));
        let files = open(&second, MAX_OPEN_FILES);
        assert_eq!(files.len(), 2 * KEPT_OPEN_FILES + SHARED);
        assert!(all.places().is_none());
        drop(files);
        assert!(all.places().is_some());
    }
}
