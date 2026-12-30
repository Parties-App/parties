//! How many files, folders and connections the plugins have open. The server
//! may have only so many of all of them together, and whoever took them all
//! would leave the others none.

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
    open: BTreeMap<u64, Own>,
}

/// What one plugin has open.
#[derive(Debug, Default)]
struct Own {
    files: Vec<Opened>,
    connections: usize,
}

impl Own {
    fn taken(&self) -> usize {
        self.files.len() + self.connections
    }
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
        for own in self.open.values_mut() {
            own.files.retain(Opened::holds);
            taken += own.taken().max(KEPT_OPEN_FILES);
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
    /// It may have so many connections.
    pub(crate) fn places(self: &Arc<Self>, connections: usize) -> Option<Places> {
        let mut plugins = self.lock();
        if plugins.taken() + KEPT_OPEN_FILES > self.limit {
            return None;
        }
        let plugin = plugins.next;
        plugins.next += 1;
        plugins.open.insert(plugin, Own::default());
        Some(Places {
            all: Arc::clone(self),
            plugin,
            connections,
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
    /// The most connections it may have.
    connections: usize,
}

/// A place that a connection takes, or a socket that may become one, or the
/// lookup of a name. It goes back when this is dropped, or with all places of
/// the run: what outlasts that counts to nobody.
#[derive(Debug)]
pub(crate) struct Connection {
    all: Arc<AllOpen>,
    plugin: u64,
}

impl Drop for Connection {
    fn drop(&mut self) {
        // The run may be over, and its places with it. Then this one was a
        // lookup, or a connection that waited for the other side.
        if let Some(own) = self.all.lock().open.get_mut(&self.plugin) {
            own.connections -= 1;
        }
    }
}

impl Places {
    /// Takes a place for a file, opens it, and keeps the place for as long as
    /// it is open. Without a place it answers nothing.
    pub(crate) fn open<T, E>(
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
        own.files.retain(|place| matches!(place, Opened::Is(_)));
        Some(opened.map(|(answer, file)| {
            own.files.push(Opened::Is(Arc::downgrade(&file)));
            answer
        }))
    }

    fn take(&self) -> bool {
        let mut plugins = self.all.lock();
        let taken = plugins.taken();
        let own = plugins.open.entry(self.plugin).or_default();
        let is_kept = own.taken() < KEPT_OPEN_FILES;
        let is_left = own.files.len() < MAX_OPEN_FILES && taken < self.all.limit;
        if is_kept || is_left {
            own.files.push(Opened::Being);
        }
        is_kept || is_left
    }

    /// Takes a place for a connection before it is made.
    pub(crate) fn connection(&self) -> Option<Connection> {
        let mut plugins = self.all.lock();
        let taken = plugins.taken();
        let own = plugins.open.entry(self.plugin).or_default();
        let is_kept = own.taken() < KEPT_OPEN_FILES;
        if own.connections >= self.connections || !(is_kept || taken < self.all.limit) {
            return None;
        }
        own.connections += 1;
        Some(Connection {
            all: Arc::clone(&self.all),
            plugin: self.plugin,
        })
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

    const CONNECTIONS: usize = 32;

    fn connect(places: &Places, most: usize) -> Vec<Connection> {
        std::iter::from_fn(|| places.connection())
            .take(most)
            .collect()
    }

    #[test]
    fn a_plugin_has_only_so_many_connections() {
        let places = Arc::new(AllOpen::new(1000)).places(CONNECTIONS);
        let places = places.expect("room");
        let mut connections = connect(&places, 1000);
        assert_eq!(connections.len(), CONNECTIONS);
        assert_eq!(open(&places, 1).len(), 1);
        connections.pop();
        assert_eq!(connect(&places, 1000).len(), 1);
        // One that stays behind its run, as a lookup may.
        let last = connections.pop();
        drop(places);
        drop(last);
    }

    #[test]
    fn files_and_connections_share_what_the_server_has() {
        const LIMIT: usize = 3 * KEPT_OPEN_FILES;
        let all = Arc::new(AllOpen::new(LIMIT));
        let (first, second) = (all.places(CONNECTIONS), all.places(CONNECTIONS));
        let (first, second) = (first.expect("room"), second.expect("room"));
        let connections = connect(&first, 1000);
        assert_eq!(connections.len(), LIMIT - KEPT_OPEN_FILES);
        assert!(open(&first, 1).is_empty());
        // What is kept for the other is kept for both kinds together.
        let files = open(&second, KEPT_OPEN_FILES / 2);
        let more = connect(&second, 1000);
        assert_eq!(files.len() + more.len(), KEPT_OPEN_FILES);
        assert!(open(&second, 1).is_empty());
    }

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
        let places = Arc::new(AllOpen::new(1000))
            .places(CONNECTIONS)
            .expect("room");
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
        let places = Arc::new(AllOpen::new(1000))
            .places(CONNECTIONS)
            .expect("room");
        for _ in 0..=MAX_OPEN_FILES {
            let failed = places.open(|| Err::<((), Arc<File>), _>(()));
            assert_eq!(failed, Some(Err(())));
        }
    }

    #[test]
    fn some_places_are_kept_for_each() {
        const SHARED: usize = 5;
        let all = Arc::new(AllOpen::new(2 * KEPT_OPEN_FILES + SHARED));
        let (first, second) = (all.places(CONNECTIONS), all.places(CONNECTIONS));
        let (first, second) = (first.expect("room"), second.expect("room"));
        assert!(all.places(CONNECTIONS).is_none());
        let files = open(&first, MAX_OPEN_FILES);
        assert_eq!(files.len(), KEPT_OPEN_FILES + SHARED);
        assert_eq!(open(&second, MAX_OPEN_FILES).len(), KEPT_OPEN_FILES);
        drop((files, first));
        let files = open(&second, MAX_OPEN_FILES);
        assert_eq!(files.len(), 2 * KEPT_OPEN_FILES + SHARED);
        assert!(all.places(CONNECTIONS).is_none());
        drop(files);
        assert!(all.places(CONNECTIONS).is_some());
    }

    /// What a plugin really has.
    type Has = (Places, Vec<Arc<File>>, Vec<Connection>);

    /// Numbers without an order that are the same each time.
    fn numbers() -> impl FnMut(usize) -> usize {
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        move |most| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % most
        }
    }

    #[test]
    fn whatever_happens_the_books_have_what_is_open() {
        const LIMIT: usize = 70;
        const MOST: usize = 12;
        let all = Arc::new(AllOpen::new(LIMIT));
        let mut number = numbers();
        let mut plugins: Vec<Option<Has>> = (0..6).map(|_| None).collect();
        // Connections that outlive their run, as a lookup may.
        let mut left = Vec::new();
        let (mut given, mut refused) = (0, 0);
        for _ in 0..20_000 {
            let taken = plugins.iter().flatten();
            let taken = taken.map(|(_, files, connections)| {
                (files.len() + connections.len()).max(KEPT_OPEN_FILES)
            });
            let taken: usize = taken.sum();
            let (which, what) = (number(6), number(20));
            let Some((places, files, connections)) = &mut plugins[which] else {
                let places = all.places(MOST);
                assert_eq!(places.is_some(), taken + KEPT_OPEN_FILES <= LIMIT);
                plugins[which] = places.map(|places| (places, Vec::new(), Vec::new()));
                continue;
            };
            let has_room = files.len() + connections.len() < KEPT_OPEN_FILES || taken < LIMIT;
            match what {
                0 => {
                    let (_, _, connections) = plugins[which].take().expect("it runs");
                    left.extend(connections);
                }
                1 => left.clear(),
                2..8 => {
                    let new = connect(places, 1);
                    let expected = has_room && connections.len() < MOST;
                    assert_eq!(new.len(), usize::from(expected));
                    given += new.len();
                    refused += 1 - new.len();
                    connections.extend(new);
                }
                8..14 => {
                    let new = open(places, 1);
                    assert_eq!(new.len(), usize::from(has_room));
                    files.extend(new);
                }
                14..17 if !files.is_empty() => drop(files.swap_remove(number(files.len()))),
                17.. if !connections.is_empty() => {
                    drop(connections.swap_remove(number(connections.len())));
                }
                _ => {}
            }
        }
        assert!(given > 1000 && refused > 100, "{given} {refused}");
        plugins.clear();
        left.clear();
        assert!(all.lock().open.is_empty());
    }
}
