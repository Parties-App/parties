//! A page as it is shown: with the places of its nodes, its texts and its
//! people. It is made as a whole and never changed, so whoever draws sees one
//! page and not half of two.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use lurq::core::Signal;
use parties_plugin_api::page::{Difference, Node, Page};

use super::{
    board::PagePerson,
    place::asked_of_holder,
    words::{Words, plain},
};

/// The most nodes of a page that are faded as a whole. Each is drawn into a
/// picture of its own first, and there may be two thousand of them; one more
/// is drawn as if it had an opacity of 1, or not at all if that is 0.
pub(super) const MAX_FADED: usize = 64;

/// See the module.
#[derive(Clone, Default)]
pub(super) struct Shown {
    pub page: Arc<Page>,
    pub spots: Arc<HashMap<Arc<str>, Spot>>,
    pub words: Arc<Words>,
    pub people: Arc<HashMap<u64, PagePerson>>,
    pub speaking: Arc<BTreeSet<u64>>,
    /// The first [`MAX_FADED`] nodes that are seen in part.
    pub faded: Arc<HashSet<u32>>,
}

/// Where a node is in the list of the page, and what wakes what draws it.
#[derive(Clone)]
pub(super) struct Spot {
    pub index: u32,
    pub parent: Option<u32>,
    /// Counts how often it is to be drawn anew.
    pub wakes: Signal<u32>,
}

impl Shown {
    pub fn node(&self, key: &str) -> Option<(u32, &Node)> {
        let index = self.spots.get(key)?.index;
        Some((index, self.at(index)?))
    }

    pub fn at(&self, index: u32) -> Option<&Node> {
        self.page.nodes().get(index as usize)
    }

    /// The text of an element, as it is read.
    pub fn text_of(&self, index: u32) -> &str {
        let made = self.words.of(index).text.as_deref();
        made.unwrap_or_else(|| {
            let text = self.at(index).and_then(|node| node.element.text());
            text.map_or("", plain)
        })
    }

    /// The same key as the page has it, without a copy.
    pub fn key_at(&self, index: u32) -> Option<Arc<str>> {
        let key = &*self.at(index)?.key;
        self.spots
            .get_key_value(key)
            .map(|(key, _)| Arc::clone(key))
    }

    /// In how many others it lies.
    pub fn depth_of(&self, index: u32) -> usize {
        let parent = |index: &u32| self.spots.get(&*self.at(*index)?.key)?.parent;
        std::iter::successors(parent(&index), parent).count()
    }

    pub fn wake(&self, key: &str) {
        if let Some(spot) = self.spots.get(key) {
            spot.wake();
        }
    }

    /// Wakes the nodes of which this holds, and says how many those are.
    pub fn wake_those(&self, is_one: impl Fn(&Node) -> bool) -> usize {
        let nodes = self.page.nodes().iter().filter(|node| is_one(node));
        nodes.map(|node| self.wake(&node.key)).count()
    }

    /// This page in the place of `self`: what stays has the wake it had.
    pub fn followed_by(&self, page: &Arc<Page>, difference: &Difference) -> Self {
        let is_built_alike = difference.gone.is_empty()
            && difference.new.is_empty()
            && difference.moved.is_empty()
            && self.page.nodes().len() == page.nodes().len();
        let spots = if is_built_alike {
            Arc::clone(&self.spots)
        } else {
            Arc::new(self.spots_of(page))
        };
        Self {
            page: Arc::clone(page),
            spots,
            faded: Arc::new(faded(page)),
            ..self.clone()
        }
    }

    fn spots_of(&self, page: &Page) -> HashMap<Arc<str>, Spot> {
        let mut parents = vec![None; page.nodes().len()];
        for (index, node) in (0..).zip(page.nodes()) {
            for child in &node.children {
                parents[*child as usize] = Some(index);
            }
        }
        let nodes = (0..).zip(page.nodes()).zip(parents);
        let spots = nodes.map(|((index, node), parent)| {
            let (key, wakes) = match self.spots.get_key_value(&*node.key) {
                Some((key, spot)) => (Arc::clone(key), spot.wakes.clone()),
                None => (Arc::from(&*node.key), Signal::new(0)),
            };
            let spot = Spot {
                index,
                parent,
                wakes,
            };
            (key, spot)
        });
        spots.collect()
    }

    /// Wakes what `self`, which took the place of `before`, draws otherwise.
    pub fn wakes_after(&self, before: &Self, difference: &Difference) {
        let parent_in = |shown: &Self, key: &str| {
            let parent = shown.spots.get(key)?.parent?;
            shown.key_at(parent)
        };
        let mut woken: BTreeSet<Arc<str>> = BTreeSet::new();
        for key in &difference.gone {
            woken.extend(parent_in(before, key));
            // Its key may be there again before anything of this is drawn.
            before.wake(key);
        }
        let placed = (difference.new.iter().map(|new| &new.key))
            .chain(difference.moved.iter().map(|moved| &moved.key));
        for key in placed {
            woken.extend(parent_in(before, key));
            woken.extend(parent_in(self, key));
        }
        for key in difference.changed.iter().map(|changed| &*changed.key) {
            woken.extend(
                self.spots
                    .get_key_value(key)
                    .map(|(key, _)| Arc::clone(key)),
            );
            let asks = |shown: &Self| shown.node(key).map(|(_, node)| asked_of_holder(node));
            if asks(before) != asks(self) {
                woken.extend(parent_in(self, key));
            }
        }
        for (key, spot) in self.spots.iter() {
            let had = before.spots.get(key).map(|spot| spot.index);
            let is_other = |had| {
                before.words.of(had) != self.words.of(spot.index)
                    || before.faded.contains(&had) != self.faded.contains(&spot.index)
            };
            if had.is_some_and(is_other) {
                woken.insert(Arc::clone(key));
            }
        }
        for key in woken {
            self.wake(&key);
        }
    }
}

impl Spot {
    fn wake(&self) {
        self.wakes.update(|count| *count = count.wrapping_add(1));
    }
}

/// The nodes that are drawn faded. It goes by the place in the list, so that
/// what is further out comes first.
fn faded(page: &Page) -> HashSet<u32> {
    let is_faded = |node: &Node| node.style.opacity > 0.0 && node.style.opacity < 1.0;
    let nodes = (0..).zip(page.nodes());
    let faded = nodes.filter(|(_, node)| is_faded(node));
    faded.map(|(index, _)| index).take(MAX_FADED).collect()
}
