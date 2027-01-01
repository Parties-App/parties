//! What shows pictures, and how large.
//!
//! Two thousand nodes can each show one, and the thread that decodes goes
//! through all of them to find what to make next. The window tells of its nodes
//! while it draws them and may not wait for that. So the thread has the wishes
//! for itself ([`Wished`]), and the window leaves it what changed
//! ([`Wishes`]), which it takes as a whole.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use parties_plugin_api::page::Picture;

use super::{PixelSize, covering, in_order};

/// Something shows this picture so large.
#[derive(Debug, PartialEq)]
pub(in crate::components::plugin_page) struct Wish {
    pub picture: Picture,
    pub size: PixelSize,
}

/// The wishes as the window has them, and what of them the thread does not know.
#[derive(Default)]
pub(in crate::components::plugin_page) struct Wishes {
    /// By whose they are. Each has one, the last.
    all: HashMap<u64, Arc<Wish>>,
    news: News,
}

/// By whose wishes they are. There are no more of them than there are wishes
/// now and the thread knows of, however long it does not come for them.
pub(super) type News = HashMap<u64, Change>;

pub(super) struct Change {
    /// `None` when it is taken back.
    wish: Option<Arc<Wish>>,
    /// The thread has one of it, which this takes the place of.
    is_known: bool,
}

/// The wishes as the thread that decodes knows them, in the order in which what
/// shows them came: the first ones find room.
#[derive(Default)]
pub(in crate::components::plugin_page) struct Wished(BTreeMap<u64, Arc<Wish>>);

/// A picture that is shown, and the sizes it is to be made in.
pub(super) struct Wanted {
    pub picture: Picture,
    /// Of the file these sizes are for.
    pub version: u64,
    pub sizes: Vec<PixelSize>,
}

impl Wishes {
    /// What has the number `of` shows this from now on. Whether that is another
    /// wish than it had.
    pub fn wish(&mut self, of: u64, wish: Wish) -> bool {
        let had = self.all.get(&of);
        if had.is_some_and(|had| **had == wish) {
            return false;
        }
        let is_known = had.is_some();
        let wish = Arc::new(wish);
        self.all.insert(of, Arc::clone(&wish));
        self.tell(of, is_known, Some(wish));
        true
    }

    /// It shows none any more. Whether it did.
    pub fn wish_none(&mut self, of: u64) -> bool {
        let had = self.all.remove(&of).is_some();
        if had {
            self.tell(of, true, None);
        }
        had
    }

    /// `is_known` is whether the thread has one of it, if nothing waits for it.
    fn tell(&mut self, of: u64, is_known: bool, wish: Option<Arc<Wish>>) {
        let waits = self.news.get(&of);
        let is_known = waits.map_or(is_known, |change| change.is_known);
        if wish.is_none() && !is_known {
            self.news.remove(&of);
        } else {
            self.news.insert(of, Change { wish, is_known });
        }
    }

    /// All the thread does not know yet.
    pub(super) fn news(&mut self) -> News {
        std::mem::take(&mut self.news)
    }

    #[cfg(test)]
    pub(super) fn has_news(&self) -> bool {
        !self.news.is_empty()
    }
}

impl Wished {
    pub(super) fn hear(&mut self, news: News) {
        for (of, change) in news {
            match change.wish {
                Some(wish) => self.0.insert(of, wish),
                None => self.0.remove(&of),
            };
        }
    }

    /// Every picture that is shown and can be read, in the order in which the
    /// first of what shows it came. `file_of` says the version and the size of a
    /// file. It is asked once for each picture, though two thousand nodes may
    /// show the same one.
    pub(super) fn wanted(
        &self,
        file_of: impl Fn(&Picture) -> Option<(u64, PixelSize)>,
    ) -> Vec<Wanted> {
        let mut places: HashMap<&Picture, Option<(usize, PixelSize)>> = HashMap::new();
        let mut wanted: Vec<Wanted> = Vec::new();
        for wish in self.0.values() {
            let place = places.entry(&wish.picture).or_insert_with(|| {
                let (version, size) = file_of(&wish.picture)?;
                wanted.push(Wanted {
                    picture: wish.picture.clone(),
                    version,
                    sizes: Vec::new(),
                });
                Some((wanted.len() - 1, size))
            });
            if let Some((place, of_file)) = *place {
                wanted[place].sizes.push(covering(of_file, wish.size));
            }
        }
        for one in &mut wanted {
            in_order(&mut one.sizes);
        }
        wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn so_large(side: u32) -> Wish {
        Wish {
            picture: Picture::Packed("it.png".to_owned()),
            size: (side, side),
        }
    }

    #[test]
    fn what_waits_for_the_thread_has_a_bound_however_long_it_does_not_come() {
        let mut wishes = Wishes::default();
        let mut wished = Wished::default();
        for of in 0..10 {
            assert!(wishes.wish(of, so_large(1)));
            assert!(!wishes.wish(of, so_large(1)));
        }
        wished.hear(wishes.news());
        // Ten others take the place of ten, again and again.
        for first in (0..1_000).step_by(10) {
            for of in first..first + 10 {
                assert!(wishes.wish(of + 10, so_large(2)));
                assert!(wishes.wish(of + 10, so_large(3)));
                assert!(wishes.wish_none(of) && !wishes.wish_none(of));
            }
            assert!(wishes.news.len() <= 20, "{}", wishes.news.len());
        }
        wished.hear(wishes.news());
        assert!(wished.0.keys().copied().eq(1_000..1_010));
        assert!(wished.0.values().all(|wish| **wish == so_large(3)));
        let mut now: Vec<_> = wishes.all.into_keys().collect();
        now.sort_unstable();
        assert!(wished.0.into_keys().eq(now));
    }
}
