//! Where the keyboard goes on when what had it is gone.
//!
//! A page can take a control away while the keyboard is on it. Then the next
//! thing behind it in what still holds its place gets the focus, or else the
//! nearest before it there, or else the page itself, so that Tab goes on from
//! about where it was. A page never takes a focus it does not have.
//!
//! A page that takes no keys for a while gives up what had them, and whoever
//! shows it has the keyboard meanwhile. It goes back to the same control when the
//! page takes keys again, if nothing else took it from there.
//!
//! A page that goes to another place of the window takes its keyboard along.

use std::sync::{Arc, Mutex};

use lurq::{
    components::{InputSelection, TextInputController},
    core::{ElementRef, Signal},
};
use parties_plugin_api::page::{Element, Node};

use super::{
    board::{PageBoard, locked},
    shown::Shown,
};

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
    /// What had it when the page began to take no keys.
    kept: Option<Kept>,
    /// What gets it with the next turn, as long as it is where it was left.
    back: Option<(Kept, ElementRef)>,
    /// What is chosen in the field it goes back to.
    chosen: Option<InputSelection>,
}

struct Kept {
    key: Arc<str>,
    /// The caret of a field and what was chosen in it: one that is drawn anew has
    /// its caret at the end.
    chosen: Option<InputSelection>,
    /// It is drawn in another place and takes keys on.
    moves: bool,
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
            ..Held::default()
        };
    }

    /// What was chosen in the field that gets it back now.
    pub fn chosen_before(&self) -> Option<InputSelection> {
        locked(&self.held).chosen.take()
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

    /// No node has it, nor is one to get it from another. What is to get it back
    /// is no part of that: the page is drawn anew in between.
    pub fn forget(&self) {
        let mut held = locked(&self.held);
        (held.by, held.goes) = (None, None);
    }

    /// Gives it back to what had it, if that is in `shown` and nothing else took it
    /// since.
    pub fn goes_back(&self, shown: &Shown) {
        let mut held = locked(&self.held);
        let Some((Kept { key, chosen, .. }, from)) = held.back.take() else {
            return;
        };
        let is_there = shown.node(&key).is_some_and(|(_, node)| can_have_it(node));
        if is_there && from.focus_signal().get_untracked() {
            held.goes = Some(Heir::Node(Arc::clone(&key)));
            held.chosen = chosen;
            drop(held);
            shown.wake(&key);
        }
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
            Heir::Page => self.goes_to_page(),
        }
    }

    fn goes_to_page(&self) {
        self.page.update(|count| *count = count.wrapping_add(1));
    }
}

/// Puts the caret of a field where it was, and chooses what was chosen. What is written in
/// it by now may have no such place.
pub(super) fn choose(field: &TextInputController, chosen: &InputSelection) {
    let anchor = chosen.anchor.unwrap_or(chosen.caret);
    let _ = field.select(anchor, chosen.caret);
}

impl PageBoard {
    /// Whether something of the page has the keyboard.
    pub fn has_the_keyboard(&self) -> bool {
        self.board().focus.by().is_some()
    }

    /// The page takes no keys from now on: whoever shows it has the keyboard.
    pub fn leaves_the_keyboard(&self) {
        let kept = self.what_has_it(false);
        let mut held = locked(&self.board().focus.held);
        (held.kept, held.back) = (kept, None);
    }

    /// Another view shows the page from the next picture on. It is there at once and
    /// waits for no turn: a person is about to press something on it.
    pub fn changes_views(&self) {
        if let Some(kept) = self.what_has_it(true) {
            locked(&self.board().focus.held).kept = Some(kept);
        }
        self.board().moves(true);
    }

    /// The page is laid out in its other place, and the view before is gone: what had the
    /// keyboard there has it here, at the same letter.
    pub(super) fn keyboard_arrives(&self) {
        let focus = &self.board().focus;
        let mut held = locked(&focus.held);
        let Some(Kept { key, chosen, .. }) = held.kept.take_if(|kept| kept.moves) else {
            return;
        };
        let field = self.field(&key).map(|parts| parts.edits);
        let has_it = |field: &TextInputController| {
            let place = field.element_ref();
            place.focus_signal().get_untracked()
        };
        // To the window a field is the same one in either place. It left the focus there
        // and tells nobody that it came.
        if let Some(field) = field.filter(has_it) {
            held.by = Some(key);
            drop(held);
            chosen.iter().for_each(|chosen| choose(&field, chosen));
            return;
        }
        let shown = self.board().shown();
        if shown.node(&key).is_some_and(|(_, node)| can_have_it(node)) {
            held.chosen = chosen;
            drop(held);
            focus.goes(&shown, &key);
        } else {
            held.goes = Some(Heir::Page);
            drop(held);
            focus.goes_to_page();
        }
    }

    /// No other view came. Whoever shows the page some time later begins anew, and takes
    /// the keyboard from nobody.
    pub fn stays_out_of_view(&self) {
        self.board().moves(false);
        locked(&self.board().focus.held)
            .kept
            .take_if(|kept| kept.moves);
    }

    fn what_has_it(&self, moves: bool) -> Option<Kept> {
        let key = self.board().focus.by()?;
        let field = self.field(&key);
        let chosen = field.and_then(|parts| parts.edits.selection().ok());
        Some(Kept { key, chosen, moves })
    }

    /// It takes keys again. What had the keyboard has it back, if that is still at
    /// `from`.
    pub fn has_the_keyboard_back(&self, from: &ElementRef) {
        let mut held = locked(&self.board().focus.held);
        held.back = held.kept.take().map(|kept| (kept, from.clone()));
        let is_awaited = held.back.is_some();
        drop(held);
        if is_awaited {
            self.board().draws_once_more();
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
