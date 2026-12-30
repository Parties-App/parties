//! What the host holds for a plugin beside its memory: lists of folders, the
//! samples of its sounds, the datagrams of a socket that wait.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::limits::MAX_HELD_LEN;

/// All that is held for one plugin, or for one thing of it.
#[derive(Clone, Debug)]
pub(crate) struct Holding {
    held: Arc<AtomicUsize>,
    most: usize,
}

impl Default for Holding {
    /// As much as there is for a plugin.
    fn default() -> Self {
        Self::new(MAX_HELD_LEN)
    }
}

impl Holding {
    /// With room for so many bytes.
    pub(crate) fn new(most: usize) -> Self {
        Self {
            held: Arc::default(),
            most,
        }
    }

    /// Counts so many bytes before they are held, if there is room for them.
    pub(crate) fn hold(&self, bytes: usize) -> Option<Held> {
        let more = |held: usize| {
            let held = held.checked_add(bytes)?;
            (held <= self.most).then_some(held)
        };
        let counted = self
            .held
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, more);
        counted.ok().map(|_| Held {
            all: self.clone(),
            bytes,
        })
    }
}

/// So many bytes, counted for as long as this is there.
#[derive(Debug)]
pub(crate) struct Held {
    all: Holding,
    bytes: usize,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.all.held.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_room_for_so_much_and_it_comes_back() {
        let holding = Holding::default();
        let most = holding.hold(MAX_HELD_LEN - 1).expect("room");
        assert!(holding.hold(2).is_none());
        assert!(holding.hold(usize::MAX).is_none());
        let last = holding.hold(1).expect("room");
        assert!(holding.hold(1).is_none());
        drop((most, last));
        assert!(holding.hold(MAX_HELD_LEN).is_some());
    }
}
