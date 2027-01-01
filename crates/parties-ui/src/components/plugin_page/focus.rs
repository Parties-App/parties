//! Where the keyboard goes on when what had it is gone.
//!
//! A page can take a control away while the keyboard is on it. Then the next
//! thing behind it in what still holds its place gets the focus, or else the
//! nearest before it there, or else the page itself, so that Tab goes on from
//! about where it was. A page never takes a focus it does not have.

use std::sync::{Arc, Mutex};

use lurq::core::Signal;
use parties_plugin_api::page::{Element, Node};

use super::{board::locked, shown::Shown};

/// What of the page has the focus, and where it is to go.
pub(super) struct Focus {
    held: Mutex<Held>,
    /// Counts how often it goes to the page itself.
    pub page: Signal<u32>,
}

#[derive(Default)]
struct Held {
    by: Option<Arc<str>>,
    goes: Option<Heir>,
}

/// What gets the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Heir {
    Node(Arc<str>),
    Page,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            held: Mutex::default(),
            page: Signal::new(0),
        }
    }
}

impl Focus {
    /// It came to the node with this key.
    pub fn came(&self, key: &Arc<str>) {
        *locked(&self.held) = Held {
            by: Some(Arc::clone(key)),
            goes: None,
        };
    }

    /// It left the node with this key. Where it is to go stays: the window
    /// tells this of a node that is gone, too.
    pub fn left(&self, key: &str) {
        let mut held = locked(&self.held);
        if held.by.as_deref() == Some(key) {
            held.by = None;
        }
    }

    /// Whether the node with this key has it, as far as the page was told.
    pub fn is_on(&self, key: &str) -> bool {
        locked(&self.held).by.as_deref() == Some(key)
    }

    /// No node has it, nor is one to get it.
    pub fn forget(&self) {
        *locked(&self.held) = Held::default();
    }

    /// The person goes on to the node with this key.
    pub fn goes(&self, shown: &Shown, key: &Arc<str>) {
        locked(&self.held).goes = Some(Heir::Node(Arc::clone(key)));
        shown.wake(key);
    }

    /// The key of the node that has it.
    pub fn by(&self) -> Option<Arc<str>> {
        locked(&self.held).by.clone()
    }

    /// Whether this is to take it now.
    pub fn goes_to(&self, heir: &Heir) -> bool {
        locked(&self.held).goes.as_ref() == Some(heir)
    }

    /// Hands it on where `after` took what has it away.
    pub fn hand_on(&self, before: &Shown, after: &Shown) {
        let mut held = locked(&self.held);
        let had = match (&held.goes, &held.by) {
            // It did not get there yet.
            (Some(Heir::Page), _) | (None, None) => return,
            (Some(Heir::Node(key)), _) | (None, Some(key)) => Arc::clone(key),
        };
        let Some(heir) = heir(before, after, &had) else {
            return;
        };
        held.goes = Some(heir.clone());
        drop(held);
        match heir {
            Heir::Node(key) => after.wake(&key),
            Heir::Page => self.page.update(|count| *count = count.wrapping_add(1)),
        }
    }
}

/// Who gets the focus of the node `had`. `None` while that keeps it.
fn heir(before: &Shown, after: &Shown, had: &Arc<str>) -> Option<Heir> {
    if after.node(had).is_some_and(|(_, node)| can_have_it(node)) {
        // In another place it is drawn as another thing.
        let is_moved = above(before, had).ne(above(after, had));
        return is_moved.then(|| Heir::Node(Arc::clone(had)));
    }
    let mut gone = Arc::clone(had);
    for parent in above(before, had) {
        if let Some((_, now)) = after.node(&parent) {
            let (_, was) = before.node(&parent)?;
            let place = place_of(&gone, (before, was), (after, now));
            let (ahead, behind) = now.children.split_at(place.min(now.children.len()));
            let next = behind.iter().find_map(|child| first_in(after, *child));
            let nearest = || ahead.iter().rev().find_map(|child| last_in(after, *child));
            let key = next.or_else(nearest).and_then(|at| after.key_at(at));
            return Some(key.map_or(Heir::Page, Heir::Node));
        }
        gone = parent;
    }
    Some(Heir::Page)
}

fn can_have_it(node: &Node) -> bool {
    match &node.element {
        Element::Button(button) => button.enabled,
        Element::Link(_) | Element::TextField(_) => true,
        Element::Slider(slider) => slider.enabled,
        Element::Toggle(toggle) => toggle.enabled,
        _ => false,
    }
}

/// The keys of what a node lies in, from the inside to the root.
fn above<'a>(shown: &'a Shown, key: &str) -> impl Iterator<Item = Arc<str>> + 'a {
    let parent = |key: &str| shown.key_at(shown.spots.get(key)?.parent?);
    std::iter::successors(parent(key), move |key| parent(key))
}

/// Where `key`, which lay in `was`, would be in `now`: behind the last of those
/// before it that are still there.
fn place_of(key: &str, was: (&Shown, &Node), now: (&Shown, &Node)) -> usize {
    let keys = |(shown, node): (&Shown, &Node)| -> Vec<_> {
        let children = node.children.iter();
        children.filter_map(|child| shown.key_at(*child)).collect()
    };
    let (was, now) = (keys(was), keys(now));
    let place = |key: &str| now.iter().position(|one| **one == *key);
    let ahead = was.iter().take_while(|one| ***one != *key);
    let behind = |last: Option<usize>| last.map_or(0, |last| last + 1);
    place(key).unwrap_or_else(|| behind(ahead.filter_map(|one| place(one)).last()))
}

/// All in the node with this key that can have the focus, in the order of Tab.
pub(super) fn stops_in(shown: &Shown, key: &str) -> Vec<Arc<str>> {
    let Some((at, _)) = shown.node(key) else {
        return Vec::new();
    };
    let (mut stops, mut next) = (Vec::new(), vec![at]);
    while let Some(at) = next.pop() {
        let Some(node) = shown.at(at) else {
            continue;
        };
        if can_have_it(node) {
            stops.extend(shown.key_at(at));
        }
        next.extend(node.children.iter().rev());
    }
    stops
}

/// The first in the node that can have the focus, itself among them, in the
/// order of Tab.
fn first_in(shown: &Shown, at: u32) -> Option<u32> {
    let node = shown.at(at)?;
    if can_have_it(node) {
        return Some(at);
    }
    let mut children = node.children.iter();
    children.find_map(|child| first_in(shown, *child))
}

fn last_in(shown: &Shown, at: u32) -> Option<u32> {
    let node = shown.at(at)?;
    let children = node.children.iter().rev();
    let last = children
        .into_iter()
        .find_map(|child| last_in(shown, *child));
    last.or_else(|| can_have_it(node).then_some(at))
}
