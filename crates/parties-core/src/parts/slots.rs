//! What the sessions of an engine share of the parts of plugins, and how much
//! of it is in use.

use std::sync::{Arc, Weak};

use parties_proto::bytes::Bytes;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::{PartKind, PartMemory};
use crate::limits::{
    MAX_PARTS_IN_USE, MAX_PARTS_IN_USE_OF_ALL, PART_VERSIONS_IN_A_PLACE, PART_WORK_AT_ONCE,
};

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

/// One of those that may be in use. A version of a part and the one that
/// replaces it have it together, so that an update needs no other one.
#[derive(Debug)]
struct Place {
    versions: Arc<Semaphore>,
    _of_session: OwnedSemaphorePermit,
    _of_all: OwnedSemaphorePermit,
}

/// What one version of a part has of its place. It is free again when the last
/// who holds anything of the part has let go.
#[derive(Debug)]
pub(crate) struct PartSlot {
    _version: OwnedSemaphorePermit,
    _place: Arc<Place>,
}

impl PartSlot {
    fn in_place(place: &Arc<Place>) -> Option<Arc<Self>> {
        let version = Arc::clone(&place.versions).try_acquire_owned().ok()?;
        Some(Arc::new(Self {
            _version: version,
            _place: Arc::clone(place),
        }))
    }
}

/// The places of a session, and which part of which plugin has them.
pub(crate) struct SessionSlots {
    free: PartSlots,
    /// No more than there are places.
    taken: Vec<(String, PartKind, Weak<Place>)>,
}

impl Default for SessionSlots {
    fn default() -> Self {
        Self {
            free: PartSlots::new(MAX_PARTS_IN_USE),
            taken: Vec::new(),
        }
    }
}

impl SessionSlots {
    /// `None`: as many are in use as may be, in this session or in all.
    pub fn take(&mut self, all: &PartSlots, plugin: &str, kind: PartKind) -> Option<Arc<PartSlot>> {
        self.taken.retain(|(_, _, place)| place.strong_count() > 0);
        let of_this = self.taken.iter();
        let of_this = of_this.filter(|(id, of, _)| id == plugin && *of == kind);
        let mut places = of_this.filter_map(|(_, _, place)| place.upgrade());
        if let Some(slot) = places.find_map(|place| PartSlot::in_place(&place)) {
            return Some(slot);
        }
        let place = Arc::new(Place {
            versions: Arc::new(Semaphore::new(PART_VERSIONS_IN_A_PLACE)),
            _of_session: self.free.take(kind)?,
            _of_all: all.take(kind)?,
        });
        let taken = Arc::downgrade(&place);
        self.taken.push((plugin.to_owned(), kind, taken));
        PartSlot::in_place(&place)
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

    fn session_of(places: usize) -> SessionSlots {
        SessionSlots {
            free: PartSlots::new(places),
            taken: Vec::new(),
        }
    }

    /// Two versions have a place together, whoever has them. A third needs one
    /// of its own for as long as somebody has both.
    #[test]
    fn a_part_that_replaces_another_has_its_place() {
        let mut session = session_of(1);
        let all = PartSlots::new(1);
        let mut take = |plugin| session.take(&all, plugin, PartKind::Assets);
        let old = take("cards").expect("a place");
        assert!(take("chess").is_none());
        let new = take("cards").expect("the place of the one before");
        assert!(take("cards").is_none(), "that would be three");
        drop(old);
        let newer = take("cards").expect("that of the first");
        drop((new, newer));
        assert!(take("chess").is_some());
    }

    #[test]
    fn a_part_is_in_use_until_the_last_of_its_bytes_goes() {
        let mut session = session_of(1);
        let all = PartSlots::new(2);
        let mut next = 0;
        let mut take = |kind| {
            next += 1;
            session.take(&all, &format!("plugin {next}"), kind)
        };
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
        let mut sessions: Vec<_> = (0..3).map(|_| SessionSlots::default()).collect();
        for kind in [PartKind::Assets, PartKind::Code] {
            let all_of = |session: &mut SessionSlots| {
                let mut plugins = (0..).map(|number: usize| number.to_string());
                let take = || session.take(&store.slots, &plugins.next()?, kind);
                core::iter::from_fn(take).collect()
            };
            let mut held: Vec<Vec<_>> = sessions.iter_mut().map(all_of).collect();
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
            assert!(sessions[2].take(&store.slots, "one", kind).is_some());
        }
    }
}
