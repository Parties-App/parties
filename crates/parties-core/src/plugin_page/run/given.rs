//! The pictures a plugin gave its activity, as far as a page shows them.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use parties_proto::bytes::Bytes;
use parties_proto::limits::MAX_PAGE_PICTURES;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use crate::limits::{MAX_GIVEN_PICTURES_LEN, PAGE_PICTURE_AGAIN_AFTER};

const KIB: usize = 1024;

/// How much of them there may be in all pages together, by the KiB.
pub(super) struct GivenRoom(Arc<Semaphore>);

impl Default for GivenRoom {
    fn default() -> Self {
        Self::new(MAX_GIVEN_PICTURES_LEN)
    }
}

/// What the pages of one session have of it together: half, so that no party
/// takes all of it from the others.
#[derive(Clone)]
pub(super) struct GivenShare {
    session: Arc<Semaphore>,
    all: Arc<Semaphore>,
}

/// A file with its room, which is free again when the last who has some of its
/// bytes lets go.
struct Kept {
    file: Vec<u8>,
    _room: [OwnedSemaphorePermit; 2],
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

    /// The share of one more session.
    pub fn share(&self, len: usize) -> GivenShare {
        GivenShare {
            session: Arc::new(Semaphore::new(len / KIB)),
            all: Arc::clone(&self.0),
        }
    }
}

impl GivenShare {
    /// The file, if there is room for it. It is copied, for what arrived may
    /// have more memory than it is long.
    pub fn keep(&self, file: &[u8]) -> Option<Bytes> {
        let len = u32::try_from(file.len().div_ceil(KIB)).ok()?;
        let take = |room: &Arc<Semaphore>| Arc::clone(room).try_acquire_many_owned(len).ok();
        let room = [take(&self.session)?, take(&self.all)?];
        Some(Bytes::from_owner(Kept {
            file: file.to_vec(),
            _room: room,
        }))
    }

    /// Whether there is room for a file of this length right now.
    pub fn has_room(&self, len: usize) -> bool {
        let len = len.div_ceil(KIB);
        let mut rooms = [&self.session, &self.all].into_iter();
        rooms.all(|room| room.available_permits() >= len)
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
    /// Those that came and found no room, with their length: of what is shown,
    /// and of what the server remembers.
    homeless: BTreeMap<String, usize>,
    /// When one of them may be asked for again.
    again_at: Option<Instant>,
}

impl AskedPictures {
    /// The page shows these, no more than can be known. What to ask for, in
    /// this order, so that all of them are: each that is new, and each that is
    /// forgotten for one of those. One that is known to have found no room waits
    /// for its [turn](Self::again), however often it is shown.
    pub fn show(&mut self, shown: &BTreeSet<&str>) -> Vec<String> {
        self.kept.retain(|name| shown.contains(name.as_str()));
        let is_known = |known: &VecDeque<String>, name: &str| known.iter().any(|one| one == name);
        let known = &self.known;
        self.homeless
            .retain(|name, _| shown.contains(name.as_str()) || is_known(known, name));
        let waits = shown
            .iter()
            .filter(|name| self.homeless.contains_key(**name));
        self.kept.extend(waits.map(|name| (*name).to_owned()));
        let mut asks = Vec::new();
        let is_missing = |this: &Self, name: &str| {
            let is_there = this.kept.contains(name) && is_known(&this.known, name);
            !is_there && !this.homeless.contains_key(name)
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

    /// This one came, or is none any more. `homeless` is its length when there
    /// was no room for it.
    pub fn came(&mut self, name: &str, homeless: Option<usize>) {
        match homeless {
            Some(len) => {
                self.homeless.insert(name.to_owned(), len);
                let at = || Instant::now() + PAGE_PICTURE_AGAIN_AFTER;
                self.again_at.get_or_insert_with(at);
            }
            None => {
                self.homeless.remove(name);
            }
        }
    }

    /// When to look whether there is room for one that found none.
    pub fn again_at(&self) -> Option<Instant> {
        let mut homeless = self.homeless.keys();
        let is_awaited = homeless.any(|name| self.is_shown(name));
        self.again_at.filter(|_| is_awaited)
    }

    /// Asks for one of those shown that found no room, if there is some for it
    /// now. It is one at a time, for whoever is faster takes the room, and then
    /// it came for nothing.
    pub fn again(&mut self, room: &GivenShare) -> Option<String> {
        self.again_at = Some(Instant::now() + PAGE_PICTURE_AGAIN_AFTER);
        let mut homeless = self.homeless.iter();
        let (name, _) = homeless.find(|(name, len)| self.is_shown(name) && room.has_room(**len))?;
        let name = name.clone();
        self.homeless.remove(&name);
        self.ask(&name);
        Some(name)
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
        let room = GivenRoom::new(3 * KIB).share(3 * KIB);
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

    /// What one session has is no more than its share, and what is left is for
    /// another.
    #[test]
    fn a_session_leaves_room_for_the_others() {
        let room = GivenRoom::new(4 * KIB);
        let [one, other] = [room.share(2 * KIB), room.share(2 * KIB)];
        let first = one.keep(&[1; 2 * KIB]).expect("its share");
        assert!(!one.has_room(1));
        assert_eq!(one.keep(&[1]), None);
        assert!(other.has_room(2 * KIB) && !other.has_room(2 * KIB + 1));
        let second = other.keep(&[2; 2 * KIB]).expect("the other half");
        // What is refused by one of the two takes nothing from the other.
        let third = room.share(2 * KIB);
        assert_eq!(third.keep(&[3]), None);
        drop(first);
        assert!(third.keep(&[3; 2 * KIB]).is_some());
        assert_eq!(second.len(), 2 * KIB);
    }

    /// One that found no room is asked for once there is some, one after the
    /// other, and no longer than it is shown.
    #[tokio::test(start_paused = true)]
    async fn a_picture_that_found_no_room_is_asked_for_again() {
        let room = GivenRoom::new(3 * KIB).share(3 * KIB);
        let taken = room.keep(&[1; 2 * KIB]).expect("room");
        let mut asked = AskedPictures::default();
        show(&mut asked, &names([1, 2, 3]));
        assert_eq!(asked.again_at(), None);
        for name in ["001", "002", "003"] {
            asked.came(name, Some(2 * KIB));
        }
        let first = Instant::now() + PAGE_PICTURE_AGAIN_AFTER;
        assert_eq!(asked.again_at(), Some(first));
        tokio::time::sleep_until(first).await;
        assert_eq!(asked.again(&room), None);
        assert_eq!(asked.again_at(), Some(first + PAGE_PICTURE_AGAIN_AFTER));
        drop(taken);
        assert_eq!(asked.again(&room).as_deref(), Some("001"));
        // It is on its way, and the page draws the same with one less.
        assert_eq!(show(&mut asked, &names([1, 3])), names([]));
        assert_eq!(asked.again(&room).as_deref(), Some("003"));
        assert_eq!(asked.again_at(), None);
        // It comes for nothing once more, and then there is another.
        asked.came("003", Some(2 * KIB));
        assert!(asked.again_at().is_some());
        asked.came("003", None);
        assert_eq!(asked.again_at(), None);
    }

    /// A page that shows it now and then has no more of it than one that shows
    /// it all the time.
    #[tokio::test(start_paused = true)]
    async fn a_picture_without_room_waits_for_its_turn_when_it_is_shown_again() {
        let room = GivenRoom::new(2 * KIB).share(2 * KIB);
        let taken = room.keep(&[1; KIB]).expect("room");
        let mut asked = AskedPictures::default();
        show(&mut asked, &names([1]));
        asked.came("001", Some(2 * KIB));
        let turn = asked.again_at().expect("it is awaited");
        // Nobody waits for one that is not shown.
        assert_eq!(show(&mut asked, &names([2])), names([2]));
        assert_eq!(asked.again_at(), None);
        for _ in 0..3 {
            assert_eq!(show(&mut asked, &names([1])), names([]));
            assert!(asked.is_shown("001"));
            assert_eq!(asked.again_at(), Some(turn));
            assert_eq!(show(&mut asked, &names([])), names([]));
        }
        drop(taken);
        // There is room, and nobody to have it.
        assert_eq!(asked.again(&room), None);
        show(&mut asked, &names([1]));
        assert_eq!(asked.again(&room).as_deref(), Some("001"));

        // Nor is it asked for at once when the server forgets it for others.
        asked.came("001", Some(2 * KIB));
        let most = MAX_PAGE_PICTURES;
        show(&mut asked, &names(1..=most));
        let others = names(most + 1..2 * most);
        let shown = [names([1]), others.clone()].concat();
        assert_eq!(show(&mut asked, &shown), others);
        assert_eq!(asked.again(&room).as_deref(), Some("001"));

        // The server remembers so many, and this no more of what is not shown.
        asked.came("001", Some(2 * KIB));
        assert_eq!(show(&mut asked, &names(200..200 + most)).len(), most);
        show(&mut asked, &names([]));
        assert!(asked.homeless.is_empty());
        assert_eq!(show(&mut asked, &names([1])), names([1]));
    }
}
