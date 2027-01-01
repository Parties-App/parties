//! Whether a switch is on.

use std::{sync::Arc, time::Instant};

use lurq::core::Signal;
use parties_plugin_api::page::{Action, Element, Toggle};

use super::{Control, Set, heard::ANSWERS_WITHIN, set};
use crate::components::plugin_page::board::{PageBoard, locked};

/// See the module.
///
/// It has two places only, so an echo is not to be told from a page that turns
/// it back. What the next page says counts, whatever it knew: a page that was
/// under way turns it back until the one that answers. When none comes, it is the
/// one before that counts.
pub(super) struct Switch {
    is_on: Signal<bool>,
    /// When the person turned it over. No page came since.
    turned: Option<Instant>,
    /// What the page wants once it is drawn.
    waits: Option<bool>,
}

impl Control for Switch {
    type Said<'a> = &'a Toggle;

    fn of(toggle: &Toggle) -> Self {
        Self {
            is_on: Signal::new(toggle.on),
            turned: None,
            waits: None,
        }
    }

    fn begins_anew(&mut self, toggle: &Toggle) {
        self.gives_way(toggle);
    }

    fn says(&mut self, toggle: &Toggle, _now: Instant) {
        self.gives_way(toggle);
    }

    fn gives_way(&mut self, toggle: &Toggle) {
        self.turned = None;
        self.waits = Some(toggle.on);
    }

    fn settles_at(&self) -> Option<Instant> {
        self.turned.map(|at| at + ANSWERS_WITHIN)
    }

    fn sets(&mut self, sets: &mut Vec<Set>) {
        if let Some(is_on) = self.waits.take() {
            sets.push(Set::On(self.is_on.clone(), is_on));
        }
    }
}

impl PageBoard {
    /// Whether the switch with this key is on. `None` once no page has it.
    pub(in super::super) fn is_on(&self, key: &str) -> Option<Signal<bool>> {
        let mut held = locked(&self.board().controls.0);
        held.switches.get(key).map(|switch| switch.is_on.clone())
    }

    /// The person turned it over.
    pub(in super::super) fn turned(&self, key: &Arc<str>) {
        let shown = self.board().shown();
        let node = shown.node(key).map(|(_, node)| &node.element);
        if !matches!(node, Some(Element::Toggle(toggle)) if toggle.enabled) {
            return;
        }
        let now = self.board().turns.now();
        let mut held = locked(&self.board().controls.0);
        let Some(switch) = held.switches.get(key) else {
            return;
        };
        // The page that waits said that before.
        switch.waits = None;
        let signal = switch.is_on.clone();
        let is_on = !signal.get_untracked();
        switch.turned = Some(now);
        let settles_at = switch.settles_at();
        drop(held);
        set(&signal, is_on);
        self.board().acts(Action::Toggled(key.to_string(), is_on));
        self.awaits(settles_at);
    }
}
