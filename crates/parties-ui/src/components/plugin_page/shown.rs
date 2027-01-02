//! A page as it is shown: with the places of its nodes, its texts and its
//! people. It is made as a whole and never changed, so whoever draws sees one
//! page and not half of two.

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use lurq::core::Signal;
use parties_plugin_api::page::{Difference, Element, Node, Page};

use super::{
    board::PagePerson,
    place::asked_of_holder,
    words::{Words, plain},
};
use crate::components::control::INERT;

/// So many nodes that changed are drawn anew each by itself. For each the toolkit
/// looks through all that is in the window, this page and the others, for where
/// it lies: two thousand nodes of four full pages took it seconds. More than
/// these are drawn with all they lie in, from the root on: that is one.
pub(super) const MAX_BY_THEMSELVES: usize = 64;

/// See the module.
#[derive(Clone, Default)]
pub(super) struct Shown {
    pub page: Arc<Page>,
    pub words: Arc<Words>,
    pub people: Arc<HashMap<u64, PagePerson>>,
    pub speaking: Arc<BTreeSet<u64>>,
    /// Of the page, by the keys.
    pub spots: Arc<HashMap<Arc<str>, Spot>>,
    /// Of the page, by the places: how much of a node is seen, with all it lies
    /// in.
    pub seen: Arc<Vec<f32>>,
}

/// Where a node is in the list of the page, and what wakes what draws it.
#[derive(Clone)]
pub(super) struct Spot {
    pub index: u32,
    pub parent: Option<u32>,
    /// Counts how often it is to be drawn anew.
    pub wakes: Signal<u32>,
}

/// What is to be drawn anew once a page takes the place of another one, by the
/// keys.
#[derive(Default)]
pub(super) struct Wakes {
    /// All at once: with a part of them the window would show half of two pages.
    pub together: BTreeSet<Arc<str>>,
    /// Members who have a picture now, another name, or speak: some after the
    /// others.
    pub each: Vec<Arc<str>>,
}

/// A node as it is to be drawn, and the page it is of.
pub(super) struct Seen {
    pub shown: Arc<Shown>,
    pub index: u32,
    /// How often the page had it drawn anew.
    pub wakes: u32,
}

impl Seen {
    pub fn node(&self) -> &Node {
        // It was found there, and a page is never changed.
        &self.shown.page.nodes()[self.index as usize]
    }

    /// The text of its element.
    pub fn text(&self) -> &str {
        self.shown.text_of(self.index)
    }

    /// Its name, if that says something.
    pub fn name(&self) -> Option<&str> {
        let word = self.shown.words.of(self.index);
        let of_page = || self.node().name.as_ref().map(super::words::plain);
        let name = word.name.as_deref().or_else(of_page);
        name.filter(|name| !name.is_empty())
    }

    /// How much of it is seen, from 0 to 1.
    pub fn opacity(&self) -> f32 {
        self.shown.seen_at(self.index)
    }
}

impl Wakes {
    /// These are to be drawn anew as well.
    pub fn adds(&mut self, keys: BTreeSet<Arc<str>>, shown: &Shown) {
        self.together.extend(keys);
        if self.together.len() > MAX_BY_THEMSELVES {
            shown.add_holders(&mut self.together);
        }
    }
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
        self.key(&self.at(index)?.key)
    }

    fn key(&self, key: &str) -> Option<Arc<str>> {
        self.spots
            .get_key_value(key)
            .map(|(key, _)| Arc::clone(key))
    }

    /// The keys of the nodes of which this holds.
    pub fn keys_of(&self, is_one: impl Fn(&Node) -> bool) -> Vec<Arc<str>> {
        let nodes = self.page.nodes().iter().filter(|node| is_one(node));
        nodes.filter_map(|node| self.key(&node.key)).collect()
    }

    pub fn wake(&self, key: &str) {
        if let Some(spot) = self.spots.get(key) {
            spot.wakes.update(|count| *count = count.wrapping_add(1));
        }
    }

    /// Has all of these drawn anew: many of them as one.
    pub fn wakes_all(&self, keys: BTreeSet<Arc<str>>) {
        let mut wakes = Wakes::default();
        wakes.adds(keys, self);
        for key in &wakes.together {
            self.wake(key);
        }
    }

    /// The page, texts and people of `self` as they take the place of `drawn`,
    /// and what the window has to do for that. What stays has the wake it had.
    pub fn in_place_of(&self, drawn: &Self) -> (Self, Wakes) {
        let is_same = Arc::ptr_eq(&self.page, &drawn.page);
        let difference = if is_same {
            Difference::default()
        } else {
            Difference::between(&drawn.page, &self.page)
        };
        let is_built_alike = difference.gone.is_empty()
            && difference.new.is_empty()
            && difference.moved.is_empty()
            && self.page.nodes().len() == drawn.page.nodes().len();
        let spots = if is_built_alike {
            Arc::clone(&drawn.spots)
        } else {
            Arc::new(drawn.spots_of(&self.page))
        };
        let seen = if is_same {
            Arc::clone(&drawn.seen)
        } else {
            Arc::new(seen(&self.page))
        };
        let after = Self {
            spots,
            seen,
            ..self.clone()
        };
        let wakes = after.wakes_after(drawn, &difference);
        (after, wakes)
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

    fn wakes_after(&self, before: &Self, difference: &Difference) -> Wakes {
        let parent_in = |shown: &Self, key: &str| {
            let parent = shown.spots.get(key)?.parent?;
            shown.key_at(parent)
        };
        let mut wakes = Wakes::default();
        let together = &mut wakes.together;
        for key in &difference.gone {
            together.extend(parent_in(before, key));
        }
        let placed = (difference.new.iter().map(|new| &new.key))
            .chain(difference.moved.iter().map(|moved| &moved.key));
        for key in placed {
            together.extend(parent_in(before, key));
            together.extend(parent_in(self, key));
        }
        for key in difference.changed.iter().map(|changed| &*changed.key) {
            together.extend(self.key(key));
            let asks = |shown: &Self| shown.node(key).map(|(_, node)| asked_of_holder(node));
            if asks(before) != asks(self) {
                together.extend(parent_in(self, key));
            }
        }
        for (key, spot) in self.spots.iter() {
            let Some(had) = before.spots.get(key).map(|spot| spot.index) else {
                continue;
            };
            let is_other = before.words.of(had) != self.words.of(spot.index)
                || before.seen_at(had) != self.seen_at(spot.index)
                || self.has_lost_a_face(before, spot.index);
            if is_other {
                together.insert(Arc::clone(key));
            } else if self.is_another_member(before, spot.index) {
                wakes.each.push(Arc::clone(key));
            }
        }
        if wakes.together.len() > MAX_BY_THEMSELVES {
            self.add_holders(&mut wakes.together);
        }
        wakes
    }

    /// Adds all that these nodes lie in, up to the root.
    pub fn add_holders(&self, keys: &mut BTreeSet<Arc<str>>) {
        let parent_of = |key: &str| self.key_at(self.spots.get(key)?.parent?);
        let mut holders = BTreeSet::new();
        for key in &*keys {
            let mut holder = parent_of(key);
            // What holds one that is there already is there as well.
            while let Some(key) = holder.filter(|key| !holders.contains(key)) {
                holder = parent_of(&key);
                holders.insert(key);
            }
        }
        keys.append(&mut holders);
    }

    /// How much is seen of the node at this place, from 0 to 1.
    pub fn seen_at(&self, index: u32) -> f32 {
        self.seen.get(index as usize).copied().unwrap_or(1.0)
    }

    /// Whether the member had a picture that is not theirs any more. Who shows it
    /// is not drawn later: its pixels would be held for that and count nowhere.
    fn has_lost_a_face(&self, before: &Self, index: u32) -> bool {
        let Some(Element::Avatar(id)) = self.at(index).map(|node| &node.element) else {
            return false;
        };
        let face_in = |shown: &Self| {
            shown
                .people
                .get(id)?
                .avatar
                .picture
                .as_ref()
                .map(|it| it.key)
        };
        face_in(before).is_some_and(|had| face_in(self) != Some(had))
    }

    fn is_another_member(&self, before: &Self, index: u32) -> bool {
        let Some(Element::Avatar(id)) = self.at(index).map(|node| &node.element) else {
            return false;
        };
        before.people.get(id) != self.people.get(id)
            || before.speaking.contains(id) != self.speaking.contains(id)
    }
}

/// What is faded, and what lies in it, is drawn in paler colours: a layer of
/// the toolkit would be as large as the window, for each. A control that is off
/// is paler for the same reason. Not in it is how pale something is that lies
/// directly in a scene: [`flights`](super::flights) say how that is drawn.
fn seen(page: &Page) -> Vec<f32> {
    let nodes = page.nodes();
    let mut seen = vec![1.0; nodes.len()];
    if let (Some(seen), Some(root)) = (seen.first_mut(), nodes.first()) {
        *seen = root.style.opacity;
    }
    // What holds something comes before it.
    for (at, node) in nodes.iter().enumerate() {
        let is_off = match &node.element {
            Element::Button(button) => !button.enabled,
            Element::Slider(slider) => !slider.enabled,
            Element::Toggle(toggle) => !toggle.enabled,
            _ => false,
        };
        seen[at] *= if is_off { INERT } else { 1.0 };
        let is_scene = matches!(node.element, Element::Scene(_));
        for child in &node.children {
            let own = nodes[*child as usize].style.opacity;
            seen[*child as usize] = seen[at] * if is_scene { 1.0 } else { own };
        }
    }
    seen
}
