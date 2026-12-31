//! The parts of plugins the cache on disk did not take.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use parties_proto::bytes::Bytes;

use crate::engine::SessionId;
use crate::limits::PART_MEMORY_BYTES;
use crate::transfer::worker::Hash;

struct Row {
    /// Who has it: a party does not learn from another what a user has, here as
    /// on the disk.
    session: SessionId,
    sha512: Hash,
    bytes: Bytes,
}

/// Parts as they came, for all sessions of an engine: at most
/// [`PART_MEMORY_BYTES`] of them, the one used longest ago first out.
#[derive(Default)]
pub(crate) struct PartMemory(Mutex<VecDeque<Row>>);

impl PartMemory {
    fn rows(&self) -> std::sync::MutexGuard<'_, VecDeque<Row>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, session: SessionId, sha512: &Hash) -> Option<Bytes> {
        let mut rows = self.rows();
        let is_it = |row: &Row| row.session == session && row.sha512 == *sha512;
        let row = rows.iter().position(is_it).and_then(|at| rows.remove(at))?;
        let bytes = row.bytes.clone();
        rows.push_back(row);
        Some(bytes)
    }

    pub fn put(&self, session: SessionId, sha512: Hash, bytes: Bytes) {
        if bytes.len() > PART_MEMORY_BYTES {
            return;
        }
        // One lock for all of it: what another session adds meanwhile would not
        // be counted.
        let mut rows = self.rows();
        rows.retain(|row| (row.session, row.sha512) != (session, sha512));
        let mut held = bytes_of(&rows);
        while held + bytes.len() > PART_MEMORY_BYTES {
            let Some(oldest) = rows.pop_front() else {
                break;
            };
            held -= oldest.bytes.len();
        }
        rows.push_back(Row {
            session,
            sha512,
            bytes,
        });
    }

    /// Forgets what this session has and `stays` is not true for.
    pub fn keep_only(&self, session: SessionId, stays: impl Fn(&Hash) -> bool) {
        let mut rows = self.rows();
        rows.retain(|row| row.session != session || stays(&row.sha512));
    }

    /// How many bytes there are.
    pub fn held(&self) -> usize {
        bytes_of(&self.rows())
    }

    pub fn clear(&self) {
        self.rows().clear();
    }
}

fn bytes_of(rows: &VecDeque<Row>) -> usize {
    rows.iter().map(|row| row.bytes.len()).sum()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use super::*;

    fn part(mark: u8, len: usize) -> (Hash, Bytes) {
        ([mark; 64], Bytes::from(vec![mark; len]))
    }

    #[test]
    fn the_oldest_part_goes_when_there_is_no_room() {
        let (memory, one) = (PartMemory::default(), SessionId(1));
        let half = PART_MEMORY_BYTES / 2;
        for mark in [1, 2] {
            let (hash, bytes) = part(mark, half);
            memory.put(one, hash, bytes);
        }
        // Both fit to the byte, and the first was used last.
        assert!(memory.get(one, &[2; 64]).is_some());
        assert!(memory.get(one, &[1; 64]).is_some());
        let (hash, bytes) = part(3, 1);
        memory.put(one, hash, bytes);
        let there = |mark: u8| memory.get(one, &[mark; 64]).is_some();
        assert_eq!([1, 2, 3].map(there), [true, false, true]);
        let (hash, bytes) = part(4, PART_MEMORY_BYTES + 1);
        memory.put(one, hash, bytes);
        assert_eq!([1, 3, 4].map(there), [true, true, false]);
        memory.clear();
        assert_eq!([1, 3].map(there), [false, false]);
    }

    /// The limit is one for all sessions, whatever they do at the same time. In
    /// each round all of them begin at once with an empty memory, and each adds
    /// one part, of which the last do not fit.
    #[test]
    fn many_sessions_at_once_hold_no_more_than_one() {
        const SESSIONS: u32 = 4;
        const ROUNDS: usize = 20_000;
        let memory = PartMemory::default();
        let bytes = Bytes::from(vec![0; PART_MEMORY_BYTES / 3]);
        let (begun, ended) = (AtomicUsize::new(0), AtomicUsize::new(0));
        // Nobody sleeps: whoever is woken would come one after the other.
        let wait_for = |count: &AtomicUsize, all: usize| {
            while count.load(Ordering::Acquire) < all {
                thread::yield_now();
            }
        };
        thread::scope(|scope| {
            for session in 0..SESSIONS {
                let (memory, bytes, begun, ended) = (&memory, &bytes, &begun, &ended);
                scope.spawn(move || {
                    for round in 0..ROUNDS {
                        wait_for(begun, round + 1);
                        memory.put(SessionId(session), [1; 64], bytes.clone());
                        ended.fetch_add(1, Ordering::Release);
                    }
                });
            }
            let mut most = 0;
            for round in 0..ROUNDS {
                memory.clear();
                begun.store(round + 1, Ordering::Release);
                wait_for(&ended, (round + 1) * SESSIONS as usize);
                most = most.max(memory.held());
            }
            assert_eq!(most, 3 * bytes.len());
        });
    }

    #[test]
    fn a_session_has_only_its_own() {
        let (memory, one, two) = (PartMemory::default(), SessionId(1), SessionId(2));
        for session in [one, two] {
            let (hash, bytes) = part(1, 10);
            memory.put(session, hash, bytes);
        }
        let (hash, bytes) = part(2, 10);
        memory.put(one, hash, bytes);
        assert_eq!(memory.get(two, &[2; 64]), None);
        memory.keep_only(one, |hash| *hash == [2; 64]);
        assert_eq!(memory.get(one, &[1; 64]), None);
        assert!(memory.get(one, &[2; 64]).is_some());
        assert!(memory.get(two, &[1; 64]).is_some());
    }
}
