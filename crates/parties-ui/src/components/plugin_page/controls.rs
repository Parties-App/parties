//! What is in the fields, sliders and switches of a page. The person puts it
//! there, and the page has a say in it, each at any time: so the board keeps it
//! beside the page, for as long as that has the control.
//!
//! A page is taken by whatever thread gives it, and what it says of a control is
//! there once the window draws it. What the person does is there at once, and is
//! told right away: whoever hears it keeps the last of it for a plugin that is
//! busy, and here nothing waits.
//!
//! In the end the page is right: what the person left otherwise than it says goes
//! back to that after a while, whether it heard of it or not. Only letters stay
//! until it had them all. No control has a timer for that. The board knows when
//! the next of them is due, and looks at all of them then.

mod field;
mod heard;
mod places;
mod slider;
#[cfg(test)]
mod slow_plugin_tests;
mod switch;
mod written;

use std::{
    collections::{BTreeSet, HashMap},
    hash::{BuildHasher, RandomState},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use lurq::core::Signal;
use parties_plugin_api::page::{Element, Page};

use self::{field::Field, slider::Slider, switch::Switch};
pub(super) use self::{
    field::{FieldNote, FieldParts, Typed},
    places::{ALONG, Way},
    written::{Change, change, has_phrase, put_in},
};
use super::{
    board::{PageBoard, locked},
    shown::Shown,
};

/// So long after it was due one is looked at again that the person was busy with.
const BUSY_FOR: Duration = Duration::from_secs(1);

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
    /// None of them settles before this.
    due: Option<Instant>,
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

    /// This is to be there, whatever is.
    fn gives_way(&mut self, said: Self::Said<'_>);

    /// When it gives way to what the page says, if the person does nothing until
    /// then. `None` when it has no reason to.
    fn settles_at(&self) -> Option<Instant>;

    /// The person is in the middle of something that the board hears of later.
    fn is_busy(&self) -> bool {
        false
    }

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

    /// When the next of them settles.
    fn due(&self) -> Option<Instant> {
        let all = self.all.values();
        all.filter_map(|place| place.control.settles_at()).min()
    }

    /// Has those settle whose time has come. `said` is what the page says of each.
    /// It answers with when the next one does.
    fn settle<'a>(
        &mut self,
        said: impl Fn(&str) -> Option<C::Said<'a>>,
        now: Instant,
        settled: &mut Settled,
    ) -> Option<Instant> {
        let mut due = None;
        for (key, place) in &mut self.all {
            let control = &mut place.control;
            let waits_until = match control.settles_at() {
                Some(at) if at > now => at,
                Some(_) if control.is_busy() => now + BUSY_FOR,
                Some(_) => {
                    if let Some(said) = said(key) {
                        control.gives_way(said);
                        control.sets(&mut settled.sets);
                        settled.keys.insert(Arc::clone(key));
                    }
                    continue;
                }
                None => continue,
            };
            due = earlier(due, Some(waits_until));
        }
        due
    }
}

/// What is to be in a signal. They are set by the window alone, and while
/// nothing here is held: who hears of one may ask for the next.
enum Set {
    Text(Signal<String>, String),
    Note(Signal<Option<FieldNote>>, Option<FieldNote>),
    Place(Signal<i32>, i32),
    On(Signal<bool>, bool),
}

impl Set {
    fn set(self) {
        match self {
            Self::Text(signal, text) => set(&signal, text),
            Self::Note(signal, note) => set(&signal, note),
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

/// Those that settled.
#[derive(Default)]
struct Settled {
    keys: BTreeSet<Arc<str>>,
    sets: Vec<Set>,
}

fn earlier(one: Option<Instant>, other: Option<Instant>) -> Option<Instant> {
    one.into_iter().chain(other).min()
}

/// What a text is known by.
fn number_of(text: &str) -> u64 {
    static NUMBERS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    NUMBERS.hash_one(text)
}

impl Held {
    fn next_due(&self) -> Option<Instant> {
        let sliders_and_switches = earlier(self.sliders.due(), self.switches.due());
        earlier(self.fields.due(), sliders_and_switches)
    }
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
        held.due = held.next_due();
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
        // One that the page turned off is out of the hand that had hold of it.
        held.due = held.next_due();
        drop(held);
        for one in sets {
            one.set();
        }
    }

    /// How long it is until one settles. `None` when none does.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let due = locked(&self.0).due?;
        Some(due.saturating_duration_since(now))
    }

    /// Has those settle whose time has come, if the window draws the newest page.
    /// It answers with their keys.
    pub fn settle(&self, drawn: &Shown, now: Instant) -> BTreeSet<Arc<str>> {
        let mut settled = Settled::default();
        let mut guard = locked(&self.0);
        let held = &mut *guard;
        if !Arc::ptr_eq(&held.page, &drawn.page) || held.due.is_none_or(|due| due > now) {
            return settled.keys;
        }
        let element = |key: &str| drawn.node(key).map(|(_, node)| &node.element);
        let field = |key: &str| match element(key)? {
            Element::TextField(said) => Some((said, number_of(&said.value))),
            _ => None,
        };
        let slider = |key: &str| match element(key)? {
            Element::Slider(said) => Some(said),
            _ => None,
        };
        let switch = |key: &str| match element(key)? {
            Element::Toggle(said) => Some(said),
            _ => None,
        };
        let fields = held.fields.settle(field, now, &mut settled);
        let sliders = held.sliders.settle(slider, now, &mut settled);
        let switches = held.switches.settle(switch, now, &mut settled);
        held.due = earlier(fields, earlier(sliders, switches));
        drop(guard);
        for one in settled.sets {
            one.set();
        }
        settled.keys
    }

    /// Nobody holds a slider any more: what was drawn of them is gone.
    pub fn forgets_hands(&self) {
        let mut held = locked(&self.0);
        for place in held.sliders.all.values_mut() {
            place.control.is_held = false;
        }
        held.due = held.next_due();
    }
}

impl PageBoard {
    /// The person did something with a control, which settles then if they do no
    /// more.
    fn awaits(&self, settles_at: Option<Instant>) {
        let mut held = locked(&self.board().controls.0);
        let due = earlier(held.due, settles_at);
        let is_sooner = due != held.due;
        held.due = due;
        drop(held);
        if is_sooner {
            self.board().asks_for_turn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        components::plugin_page::{PageGiven, PageTurns},
        fixtures::plugin_pages::{
            Told,
            many::{Kind, MOST, Other, many},
        },
    };

    /// However many there are, one look at all of them is enough, and nobody is to
    /// look while there is nothing to see.
    #[test]
    fn a_full_page_of_them_settles_at_once_and_then_nothing_waits() {
        let clock = Arc::new(Mutex::new(Instant::now()));
        let goes_by = Arc::clone(&clock);
        let turns = PageTurns::by(move || *locked(&goes_by));
        let given = PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(Told::default()),
            touch: false,
            // Nothing that is done reaches the client part.
            acts: Arc::new(|_| false),
        };
        let board = PageBoard::among(given, &turns);
        let takes_turn = || {
            board.board().begins_turn();
            board.board().ends_turn();
        };
        let wait = || board.board().controls.wait(turns.now());
        let page = many(Kind::Switch, Other::Content, MOST, 0);
        board.show(&page);
        takes_turn();
        assert_eq!(wait(), None);
        let all = page.nodes().iter().filter_map(|node| match &node.element {
            Element::Toggle(toggle) => Some((Arc::from(&*node.key), toggle.on)),
            _ => None,
        });
        let all: Vec<(Arc<str>, bool)> = all.collect();
        assert_eq!(all.len(), MOST as usize);
        let is_on = |key: &str| board.is_on(key).expect("a switch").get_untracked();
        // What a page came after waits for nothing more.
        board.turned(&all[0].0);
        assert_eq!(wait(), Some(heard::ANSWERS_WITHIN));
        board.show(&many(Kind::Switch, Other::Content, MOST, 1));
        board.show(&page);
        takes_turn();
        assert_eq!(wait(), None);
        for (key, was) in &all {
            board.turned(key);
            assert_ne!(is_on(key), *was);
        }
        assert_eq!(wait(), Some(heard::ANSWERS_WITHIN));
        *locked(&clock) += heard::ANSWERS_WITHIN;
        takes_turn();
        assert!(all.iter().all(|(key, was)| is_on(key) == *was));
        assert_eq!(wait(), None);
    }
}
