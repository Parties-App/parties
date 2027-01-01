//! Where a slider stands.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use lurq::core::Signal;
use parties_plugin_api::page::{self, Action, Element};

use super::{
    Control, Set,
    heard::{Echoes, Heard, Word},
    places::{Places, Way},
    set,
};
use crate::components::plugin_page::board::{PageBoard, locked};

/// How long the echo of a place can be under way. It is shorter than that of a
/// letter: a drag passes half of the places there are, and a page that puts the
/// slider on one of them right after it means that.
const ECHOES: Echoes = Echoes::For(Duration::from_secs(1));

/// See the module.
pub(super) struct Slider {
    /// Where the slider of the client stands, along its length.
    along: Signal<i32>,
    value: f32,
    places: Places,
    heard: Heard,
    /// The pointer or a finger has hold of it.
    pub is_held: bool,
    /// What the page wants once it is drawn and nobody holds the slider.
    waits: Option<Waits>,
}

#[derive(Clone, Copy)]
struct Waits {
    places: Places,
    is_enabled: bool,
    value: f32,
    /// The value is to be there. Otherwise only what has no place on the new slider
    /// gives way to it.
    counts: bool,
    is_own: bool,
}

/// What a value is known by. There is one 0 and not two.
fn number_of(value: f32) -> u64 {
    (value + 0.0).to_bits().into()
}

impl Slider {
    fn stands(&self) -> (Signal<i32>, i32) {
        (self.along.clone(), self.places.along(self.value))
    }

    /// The person moves it there. Whether that is another place.
    fn moves(&mut self, value: f32, now: Instant) -> bool {
        if value == self.value {
            return false;
        }
        self.value = value;
        self.heard.tells(number_of(value), number_of(value), now);
        // An echo is older than this, and a word of the page's own is not.
        if let Some(waits) = &mut self.waits {
            waits.counts &= waits.is_own;
        }
        true
    }

    /// Does what the page wants, unless somebody holds it.
    fn obeys(&mut self) -> Option<(Signal<i32>, i32)> {
        let waits = self.waits?;
        if self.is_held && waits.is_enabled {
            return None;
        }
        self.waits = None;
        self.is_held = false;
        self.places = waits.places;
        if waits.counts || !self.places.holds(self.value) {
            self.value = waits.value;
            self.heard.is_shown();
        }
        Some(self.stands())
    }
}

impl Control for Slider {
    type Said<'a> = &'a page::Slider;

    fn of(slider: &page::Slider) -> Self {
        let places = Places::of(slider);
        Self {
            along: Signal::new(places.along(slider.value)),
            value: slider.value,
            places,
            heard: Heard::of(number_of(slider.value), ECHOES),
            is_held: false,
            waits: None,
        }
    }

    fn begins_anew(&mut self, slider: &page::Slider) {
        self.heard = Heard::of(number_of(slider.value), ECHOES);
        self.gives_way(slider);
    }

    fn says(&mut self, slider: &page::Slider, now: Instant) {
        let waits = self.waits;
        let (counts, is_own) = match self.heard.says(number_of(slider.value), now) {
            Word::Same => waits.map_or((false, false), |waits| (waits.counts, waits.is_own)),
            Word::Late => (false, false),
            Word::Counts => (true, self.heard.is_own()),
        };
        self.waits = Some(Waits {
            places: Places::of(slider),
            is_enabled: slider.enabled,
            value: slider.value,
            counts,
            is_own,
        });
    }

    fn gives_way(&mut self, slider: &page::Slider) {
        self.waits = Some(Waits {
            places: Places::of(slider),
            is_enabled: slider.enabled,
            value: slider.value,
            counts: true,
            is_own: true,
        });
    }

    fn settles_at(&self) -> Option<Instant> {
        let is_free = !self.is_held;
        is_free.then(|| self.heard.settles_at())?
    }

    fn sets(&mut self, sets: &mut Vec<Set>) {
        if let Some((along, place)) = self.obeys() {
            sets.push(Set::Place(along, place));
        }
    }
}

impl PageBoard {
    /// Where the slider with this key stands. `None` once no page has it.
    pub(in super::super) fn along(&self, key: &str) -> Option<Signal<i32>> {
        let mut held = locked(&self.board().controls.0);
        held.sliders.get(key).map(|slider| slider.along.clone())
    }

    /// The pointer moves it there, along its length.
    pub(in super::super) fn moved(&self, key: &Arc<str>, along: i32) {
        self.moves(key, |slider| slider.places.nearest(along, slider.value));
    }

    /// A key moves it.
    pub(in super::super) fn stepped(&self, key: &Arc<str>, way: Way) {
        self.moves(key, |slider| slider.places.from(slider.value, way));
    }

    fn moves(&self, key: &Arc<str>, to: impl FnOnce(&Slider) -> f32) {
        let can_be = self.can_be_moved(key);
        let now = self.board().turns.now();
        let mut held = locked(&self.board().controls.0);
        let Some(slider) = held.sliders.get(key) else {
            return;
        };
        let value = to(slider);
        let moved = (can_be && slider.moves(value, now)).then_some(value);
        // The client's slider stands where the pointer is, and this one at a place.
        let (along, place) = slider.stands();
        let settles_at = slider.settles_at();
        drop(held);
        set(&along, place);
        if let Some(value) = moved {
            self.board().acts(Action::Moved(key.to_string(), value));
        }
        self.awaits(settles_at);
    }

    /// The pointer or a finger takes hold of it.
    pub(in super::super) fn holds(&self, key: &str) {
        if self.can_be_moved(key)
            && let Some(slider) = locked(&self.board().controls.0).sliders.get(key)
        {
            slider.is_held = true;
        }
    }

    /// It is let go, if anybody had hold of it.
    pub(in super::super) fn lets_go(&self, key: &str) {
        let now = self.board().turns.now();
        let mut held = locked(&self.board().controls.0);
        let Some(slider) = held.sliders.get(key).filter(|slider| slider.is_held) else {
            return;
        };
        slider.is_held = false;
        slider.heard.lets_go(now);
        let (stands, settles_at) = (slider.obeys(), slider.settles_at());
        drop(held);
        if let Some((along, place)) = stands {
            set(&along, place);
        }
        self.awaits(settles_at);
    }

    fn can_be_moved(&self, key: &str) -> bool {
        let shown = self.board().shown();
        let node = shown.node(key).map(|(_, node)| &node.element);
        matches!(node, Some(Element::Slider(slider)) if slider.enabled)
    }
}
