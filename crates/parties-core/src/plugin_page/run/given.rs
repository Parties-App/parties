//! The pictures a plugin gave its activity, as far as a page shows them.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use parties_proto::bytes::Bytes;
use parties_proto::limits::MAX_PAGE_PICTURES;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::limits::MAX_GIVEN_PICTURES_LEN;

const KIB: usize = 1024;

/// How much of them there may be in all pages together, by the KiB.
pub(super) struct GivenRoom(Arc<Semaphore>);

impl Default for GivenRoom {
    fn default() -> Self {
        Self::new(MAX_GIVEN_PICTURES_LEN)
    }
}

/// A file with its room, which is free again when the last who has some of its
/// bytes lets go.
struct Kept {
    file: Vec<u8>,
    _room: OwnedSemaphorePermit,
}

impl AsRef<[u8]> for Kept {
    fn as_ref(&self) -> &[u8] {
        &self.file
    }
}

impl GivenRoom {
    fn new(len: usize) -> Self {
        Self(Arc::new(Semaphore::new(len / KIB)))
    }

    /// The file, if there is room for it. It is copied, for what arrived may
    /// have more memory than it is long.
    pub fn keep(&self, file: &[u8]) -> Option<Bytes> {
        let len = u32::try_from(file.len().div_ceil(KIB)).ok()?;
        let room = Arc::clone(&self.0).try_acquire_many_owned(len).ok()?;
        Some(Bytes::from_owner(Kept {
            file: file.to_vec(),
            _room: room,
        }))
    }
}

/// The pictures a page asked for since it began.
#[derive(Debug, Default)]
pub(super) struct AskedPictures {
    /// The last of them, the oldest first: the link and the server remember as
    /// many, in the same order, and tell of no other.
    known: VecDeque<String>,
    /// Those that were shown ever since they were asked for. The file of any
    /// other is not kept, and has to come again.
    kept: BTreeSet<String>,
}

impl AskedPictures {
    /// The page shows these, no more than can be known. What to ask for, in
    /// this order, so that all of them are: each that is new, and each that is
    /// forgotten for one of those.
    pub fn show(&mut self, shown: &BTreeSet<&str>) -> Vec<String> {
        self.kept.retain(|name| shown.contains(name.as_str()));
        let mut asks = Vec::new();
        let is_missing = |this: &Self, name: &str| {
            !this.kept.contains(name) || !this.known.iter().any(|known| known == name)
        };
        let names = shown.iter().take(MAX_PAGE_PICTURES);
        // Of each round some that are not shown are forgotten for good.
        while let Some(name) = names.clone().find(|name| is_missing(self, name)) {
            self.ask(name);
            asks.push((*name).to_owned());
        }
        asks
    }

    fn ask(&mut self, name: &str) {
        self.known.retain(|known| known != name);
        if self.known.len() >= MAX_PAGE_PICTURES {
            self.known.pop_front();
        }
        self.known.push_back(name.to_owned());
        self.kept.insert(name.to_owned());
    }

    /// Whether the page shows this one.
    pub fn is_shown(&self, name: &str) -> bool {
        self.kept.contains(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: impl IntoIterator<Item = usize>) -> Vec<String> {
        names.into_iter().map(|name| format!("{name:03}")).collect()
    }

    fn show(asked: &mut AskedPictures, shown: &[String]) -> Vec<String> {
        asked.show(&shown.iter().map(String::as_str).collect())
    }

    #[test]
    fn a_picture_is_asked_for_when_it_is_shown_and_again_when_it_comes_back() {
        let mut asked = AskedPictures::default();
        assert_eq!(show(&mut asked, &names([1, 2])), names([1, 2]));
        assert_eq!(show(&mut asked, &names([1, 2])), names([]));
        assert_eq!(show(&mut asked, &names([2])), names([]));
        assert!(!asked.is_shown("001"));
        assert_eq!(show(&mut asked, &names([1, 2])), names([1]));
    }

    /// With all of them shown one more is asked for in place of one that is
    /// gone, and none of the others is forgotten for it.
    #[test]
    fn whatever_is_shown_is_known_to_the_server() {
        let most = MAX_PAGE_PICTURES;
        let mut asked = AskedPictures::default();
        assert_eq!(show(&mut asked, &names(0..most)).len(), most);
        // The last one goes, and is the newest the server knows.
        let next = names((0..most - 1).chain([most]));
        let asks = show(&mut asked, &next);
        assert_eq!(asks[0], names([most])[0]);
        for name in &next {
            assert!(asked.known.contains(name), "{name} is forgotten");
        }
        assert_eq!(asked.known.len(), most);
        // What nobody can show does not go on for ever.
        assert_eq!(show(&mut asked, &names(200..200 + most + 1)).len(), most);
    }

    #[test]
    fn all_pages_together_have_so_much_of_them() {
        let room = GivenRoom::new(3 * KIB);
        let first = room.keep(&[1; KIB + 1]).expect("two KiB");
        assert_eq!(room.keep(&[2; KIB + 1]), None);
        let second = room.keep(&[2; KIB]).expect("the last one");
        assert_eq!(room.keep(&[3]), None);
        // Whoever has a byte of it has it.
        let piece = first.slice(..1);
        drop(first);
        assert_eq!(room.keep(&[3]), None);
        drop(piece);
        assert_eq!(room.keep(&[3]).as_deref(), Some(&[3][..]));
        assert_eq!(second.len(), KIB);
    }
}
