//! What the sessions of an engine share of the parts of plugins, and how much
//! of it is in use.

use std::sync::Arc;

use parties_proto::bytes::Bytes;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::{PartKind, PartMemory};
use crate::limits::{MAX_PARTS_IN_USE, MAX_PARTS_IN_USE_OF_ALL, PART_WORK_AT_ONCE};

/// What an engine has for the parts of plugins of all its sessions.
pub(crate) struct PartStore {
    pub memory: PartMemory,
    pub slots: PartSlots,
    /// Who unpacks a part, or reads or writes one on the disk, has one of these.
    pub work: Arc<Semaphore>,
}

impl Default for PartStore {
    fn default() -> Self {
        Self {
            memory: PartMemory::default(),
            slots: PartSlots::new(MAX_PARTS_IN_USE_OF_ALL),
            work: Arc::new(Semaphore::new(PART_WORK_AT_ONCE)),
        }
    }
}

/// How many more may be in use: of the assets, and of the code. Faces are not
/// counted.
pub(crate) struct PartSlots {
    assets: Arc<Semaphore>,
    code: Arc<Semaphore>,
}

impl Default for PartSlots {
    /// Those of a session.
    fn default() -> Self {
        Self::new(MAX_PARTS_IN_USE)
    }
}

impl PartSlots {
    fn new(each: usize) -> Self {
        Self {
            assets: Arc::new(Semaphore::new(each)),
            code: Arc::new(Semaphore::new(each)),
        }
    }

    fn take(&self, kind: PartKind) -> Option<OwnedSemaphorePermit> {
        let slots = match kind {
            PartKind::Code => &self.code,
            PartKind::Assets | PartKind::Face => &self.assets,
        };
        Arc::clone(slots).try_acquire_owned().ok()
    }
}

/// The place of one part in use. It is free again when the last who holds
/// anything of the part has let go.
#[derive(Debug)]
pub(crate) struct PartSlot {
    _of_session: OwnedSemaphorePermit,
    _of_all: OwnedSemaphorePermit,
}

impl PartSlot {
    /// `None`: as many are in use as may be, in this session or in all.
    pub fn take(session: &PartSlots, all: &PartSlots, kind: PartKind) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            _of_session: session.take(kind)?,
            _of_all: all.take(kind)?,
        }))
    }
}

/// A file of a part, which has the slot of the part for as long as anybody has
/// these bytes or some of them.
struct Held {
    file: Vec<u8>,
    _slot: Arc<PartSlot>,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        &self.file
    }
}

pub(super) fn held(file: Vec<u8>, slot: &Arc<PartSlot>) -> Bytes {
    let _slot = Arc::clone(slot);
    Bytes::from_owner(Held { file, _slot })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_in_use_until_the_last_of_its_bytes_goes() {
        let (session, all) = (PartSlots::new(1), PartSlots::new(2));
        let take = |kind| PartSlot::take(&session, &all, kind);
        let slot = take(PartKind::Assets).expect("a slot");
        let file = held(vec![7; 100], &slot);
        drop(slot);
        let piece = file.slice(10..11);
        drop(file);
        assert!(take(PartKind::Assets).is_none(), "somebody has a byte");
        assert!(take(PartKind::Code).is_some(), "the code is another");
        drop(piece);
        assert!(take(PartKind::Assets).is_some());
    }

    #[test]
    fn all_sessions_together_have_no_more_than_the_engine() {
        let store = PartStore::default();
        let sessions: Vec<_> = (0..3).map(|_| PartSlots::default()).collect();
        for kind in [PartKind::Assets, PartKind::Code] {
            let take = |session| PartSlot::take(session, &store.slots, kind);
            let all_of = |session| core::iter::from_fn(|| take(session)).collect();
            let mut held: Vec<Vec<_>> = sessions.iter().map(all_of).collect();
            let counts: Vec<_> = held.iter().map(Vec::len).collect();
            assert_eq!(
                counts,
                [
                    MAX_PARTS_IN_USE,
                    MAX_PARTS_IN_USE_OF_ALL - MAX_PARTS_IN_USE,
                    0
                ]
            );
            // What the engine did not have was not taken from the session.
            held[0].pop();
            assert!(take(&sessions[2]).is_some());
        }
    }
}
