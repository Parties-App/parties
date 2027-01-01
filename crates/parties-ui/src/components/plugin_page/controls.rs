//! What is in the fields, sliders and switches of a page. The person puts it
//! there, and the page has a say in it, each at any time: so the board keeps it
//! beside the page, for as long as that has the control.
//!
//! A page is taken by whatever thread gives it, and what it says of a control is
//! there once the window draws it. What the person does is there at once, and is
//! told right away: whoever hears it keeps the last of it for a plugin that is
//! busy, and here nothing waits.

mod field;
mod heard;
mod places;
mod slider;
mod switch;
mod written;

use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    sync::{Arc, LazyLock, Mutex},
    time::Instant,
};

use lurq::core::Signal;
use parties_plugin_api::page::{Element, Page};

use self::{field::Field, slider::Slider, switch::Switch};
pub(super) use self::{
    field::{FieldParts, Typed},
    places::{ALONG, Way},
    written::{Change, change, has_phrase, put_in},
};
use super::{board::locked, shown::Shown};

/// See the module.
#[derive(Default)]
pub(super) struct Controls(Mutex<Held>);

#[derive(Default)]
struct Held {
    /// The page whose controls these are: the newest.
    page: Arc<Page>,
    fields: Kept<Field>,
    sliders: Kept<Slider>,
    switches: Kept<Switch>,
}

/// One kind of control.
trait Control {
    /// What a page says of one.
    type Said<'a>: Copy;

    fn of(said: Self::Said<'_>) -> Self;

    /// What it was is over, but it may be drawn still: it begins anew with the
    /// signals it has.
    fn begins_anew(&mut self, said: Self::Said<'_>);

    /// The next page says this.
    fn says(&mut self, said: Self::Said<'_>, now: Instant);

    /// What the window is to set for what the pages said.
    fn sets(&mut self, sets: &mut Vec<Set>);
}

/// The controls of one kind by their keys.
struct Kept<C> {
    all: HashMap<Arc<str>, Place<C>>,
    /// Counts the pages.
    page: u64,
}

struct Place<C> {
    control: C,
    /// The last page that had it.
    page: u64,
}

impl<C> Default for Kept<C> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            page: 0,
        }
    }
}

impl<C: Control> Kept<C> {
    /// The next page has these. One it does not have stays only for as long as
    /// something may draw it.
    fn takes<'a>(
        &mut self,
        said: impl IntoIterator<Item = (&'a str, C::Said<'a>)>,
        is_drawn: impl Fn(&str) -> bool,
        now: Instant,
    ) {
        let before = self.page;
        self.page += 1;
        let page = self.page;
        for (key, said) in said {
            let Some(place) = self.all.get_mut(key) else {
                let control = C::of(said);
                self.all.insert(Arc::from(key), Place { control, page });
                continue;
            };
            if place.page == before {
                place.control.says(said, now);
            } else {
                place.control.begins_anew(said);
            }
            place.page = page;
        }
        self.all
            .retain(|key, place| place.page == page || is_drawn(key));
    }

    fn get(&mut self, key: &str) -> Option<&mut C> {
        self.all.get_mut(key).map(|place| &mut place.control)
    }

    /// What its page does not have is not drawn any more.
    fn sets(&mut self, sets: &mut Vec<Set>) {
        let page = self.page;
        self.all.retain(|_, place| place.page == page);
        for place in self.all.values_mut() {
            place.control.sets(sets);
        }
    }
}

/// What is to be in a signal. They are set by the window alone, and while
/// nothing here is held: who hears of one may ask for the next.
enum Set {
    Text(Signal<String>, String),
    Place(Signal<i32>, i32),
    On(Signal<bool>, bool),
}

impl Set {
    fn set(self) {
        match self {
            Self::Text(signal, text) => set(&signal, text),
            Self::Place(signal, place) => set(&signal, place),
            Self::On(signal, is_on) => set(&signal, is_on),
        }
    }
}

/// What stands there already is not set again: that would draw the control anew
/// for nothing.
fn set<T: PartialEq + Send + Sync + 'static>(signal: &Signal<T>, value: T) {
    if signal.with_untracked(|had| *had != value) {
        signal.set(value);
    }
}

/// What a text is known by.
fn number_of(text: &str) -> u64 {
    static NUMBERS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    NUMBERS.hash_one(text)
}

impl Controls {
    /// The page of `next` is the newest from now on. These others may be drawn.
    pub fn takes(&self, next: &Shown, others: [&Shown; 2], now: Instant) {
        let is_drawn = |key: &str| others.iter().any(|shown| shown.node(key).is_some());
        let nodes = next.page.nodes();
        // All of them are numbered before anything is held: the window waits for
        // whoever holds them, and each can have a thousand letters.
        let fields: Vec<_> = nodes
            .iter()
            .filter_map(|node| match &node.element {
                Element::TextField(said) => Some((&*node.key, (said, number_of(&said.value)))),
                _ => None,
            })
            .collect();
        let sliders = nodes.iter().filter_map(|node| match &node.element {
            Element::Slider(said) => Some((&*node.key, said)),
            _ => None,
        });
        let switches = nodes.iter().filter_map(|node| match &node.element {
            Element::Toggle(said) => Some((&*node.key, said)),
            _ => None,
        });
        let mut held = locked(&self.0);
        held.page = Arc::clone(&next.page);
        held.fields.takes(fields, is_drawn, now);
        held.sliders.takes(sliders, is_drawn, now);
        held.switches.takes(switches, is_drawn, now);
    }

    /// The window draws `page`: what that says is there now. If another one was
    /// taken meanwhile, that is about to follow, and what it says waits for it.
    pub fn sets(&self, page: &Arc<Page>) {
        let mut sets = Vec::new();
        let mut held = locked(&self.0);
        if !Arc::ptr_eq(&held.page, page) {
            return;
        }
        held.fields.sets(&mut sets);
        held.sliders.sets(&mut sets);
        held.switches.sets(&mut sets);
        drop(held);
        for one in sets {
            one.set();
        }
    }

    /// Nobody holds a slider any more: what was drawn of them is gone.
    pub fn forgets_hands(&self) {
        for place in locked(&self.0).sliders.all.values_mut() {
            place.control.is_held = false;
        }
    }
}
