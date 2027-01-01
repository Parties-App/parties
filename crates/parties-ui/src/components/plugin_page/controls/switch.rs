//! Whether a switch is on.

use std::{sync::Arc, time::Instant};

use lurq::core::Signal;
use parties_plugin_api::page::{Action, Element, Toggle};

use super::{Control, Set, set};
use crate::components::plugin_page::board::{PageBoard, locked};

/// See the module.
///
/// It has two places only, so an echo is not to be told from a page that turns
/// it back. What the next page says counts, whatever it knew: a page that was
/// under way turns it back until the one that answers.
pub(super) struct Switch {
    is_on: Signal<bool>,
    /// What the page wants once it is drawn.
    waits: Option<bool>,
}

impl Control for Switch {
    type Said<'a> = &'a Toggle;

    fn of(toggle: &Toggle) -> Self {
        Self {
            is_on: Signal::new(toggle.on),
            waits: None,
        }
    }

    fn begins_anew(&mut self, toggle: &Toggle) {
        self.waits = Some(toggle.on);
    }

    fn says(&mut self, toggle: &Toggle, _now: Instant) {
        self.waits = Some(toggle.on);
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
        let mut held = locked(&self.board().controls.0);
        let Some(switch) = held.switches.get(key) else {
            return;
        };
        // The page that waits said that before.
        switch.waits = None;
        let signal = switch.is_on.clone();
        drop(held);
        let is_on = !signal.get_untracked();
        set(&signal, is_on);
        self.board().acts(Action::Toggled(key.to_string(), is_on));
    }
}
