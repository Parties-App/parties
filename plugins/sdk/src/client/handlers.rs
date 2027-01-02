//! What it means when somebody does something on a page. The client says the
//! key of the node, and the plugin hears the value it gave that node.

use std::collections::HashMap;

/// For how long what is done counts for the page before, in milliseconds.
///
/// A page that changes under a finger is pressed as it was: nobody reacts to
/// what is new within this time. So when a button means something else since
/// less than this, its press brings what it meant before.
pub const PRESS_MEANT_BEFORE_MS: u64 = 200;

type Of<T, A> = Box<dyn Fn(T) -> A>;
type OfMove<A> = Box<dyn Fn(usize, Option<usize>) -> A>;

/// What the things of one node mean.
pub(super) enum Handler<A> {
    Button(A),
    Field {
        typed: Option<Of<String, A>>,
        entered: Option<Of<String, A>>,
    },
    Slider(Of<f32, A>),
    Toggle(Of<bool, A>),
    /// Of a list whose things can be moved: what it means that the thing at
    /// one place is to stand before that at another, and the keys of both.
    List {
        moved: OfMove<A>,
        keys: Vec<String>,
    },
}

/// What somebody did, by the keys of the page.
pub(super) enum Done {
    Pressed(String),
    Typed(String, String),
    Entered(String, String),
    Slid(String, f32),
    Turned(String, bool),
    MovedTo(String, Option<String>),
}

impl Done {
    fn key(&self) -> &str {
        match self {
            Self::Pressed(key)
            | Self::Typed(key, _)
            | Self::Entered(key, _)
            | Self::Slid(key, _)
            | Self::Turned(key, _)
            | Self::MovedTo(key, _) => key,
        }
    }
}

impl<A: Clone + PartialEq> Handler<A> {
    /// What this means here, if it can be done to such a node.
    fn meant(&self, done: &Done) -> Option<A> {
        match (self, done) {
            (Self::Button(act), Done::Pressed(_)) => Some(act.clone()),
            (Self::Field { typed, .. }, Done::Typed(_, text)) => {
                typed.as_ref().map(|typed| typed(text.clone()))
            }
            (Self::Field { entered, .. }, Done::Entered(_, text)) => {
                entered.as_ref().map(|entered| entered(text.clone()))
            }
            (Self::Slider(slid), Done::Slid(_, value)) => Some(slid(*value)),
            (Self::Toggle(turned), Done::Turned(_, on)) => Some(turned(*on)),
            (Self::List { moved, keys }, Done::MovedTo(key, before)) => {
                let place = |key: &String| keys.iter().position(|one| one == key);
                let before = match before {
                    Some(before) => Some(place(before)?),
                    None => None,
                };
                Some(moved(place(key)?, before))
            }
            _ => None,
        }
    }

    /// Whether both mean the same. Two functions are compared by what they
    /// make of one thing somebody could do.
    fn means_the_same(&self, other: &Self) -> bool {
        let none = String::new;
        let of_both = match self {
            Self::Button(_) => Done::Pressed(none()),
            Self::Field { typed: Some(_), .. } => Done::Typed(none(), none()),
            Self::Field { .. } => Done::Entered(none(), none()),
            Self::Slider(_) => Done::Slid(none(), 0.0),
            Self::Toggle(_) => Done::Turned(none(), true),
            // The things of a list are known by their keys.
            Self::List { .. } => return matches!(other, Self::List { .. }),
        };
        self.meant(&of_both) == other.meant(&of_both)
    }
}

/// What everything on the page means, and what it meant until just now.
pub(super) struct Handlers<A> {
    now: HashMap<String, Handler<A>>,
    /// With the time the page lost it.
    before: HashMap<String, (Handler<A>, u64)>,
    /// The lists of the page before. A neighbour that is gone is found there.
    lists_before: Vec<Handler<A>>,
}

impl<A> Default for Handlers<A> {
    fn default() -> Self {
        Self {
            now: HashMap::new(),
            before: HashMap::new(),
            lists_before: Vec::new(),
        }
    }
}

impl<A: Clone + PartialEq> Handlers<A> {
    /// There is a new page.
    pub(super) fn replace(&mut self, new: HashMap<String, Handler<A>>, now_ms: u64) {
        self.before.retain(|_, (_, lost)| counts(*lost, now_ms));
        let old = std::mem::replace(&mut self.now, new);
        self.lists_before.clear();
        for (key, handler) in old {
            if matches!(handler, Handler::List { .. }) {
                self.lists_before.push(handler);
                continue;
            }
            let new = self.now.get(&key);
            if !new.is_some_and(|new| new.means_the_same(&handler)) {
                // Of several that came and went meanwhile the first was seen.
                self.before.entry(key).or_insert((handler, now_ms));
            }
        }
    }

    /// What it means that this was done. None for a node that is gone for
    /// longer, and for what the plugin does not want to hear.
    pub(super) fn meant(&self, done: &Done, now_ms: u64) -> Option<A> {
        if matches!(done, Done::MovedTo(..)) {
            let lists = self.now.values().chain(&self.lists_before);
            return lists.filter_map(|list| list.meant(done)).next();
        }
        let before = self.before.get(done.key());
        let before = before.filter(|(_, lost)| counts(*lost, now_ms));
        before
            .and_then(|(handler, _)| handler.meant(done))
            .or_else(|| self.now.get(done.key())?.meant(done))
    }
}

/// Whether what the page lost then still counts.
fn counts(lost_ms: u64, now_ms: u64) -> bool {
    now_ms < lost_ms.saturating_add(PRESS_MEANT_BEFORE_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(buttons: &[(&str, u32)]) -> HashMap<String, Handler<u32>> {
        let buttons = buttons.iter();
        let named = buttons.map(|(key, act)| ((*key).to_owned(), Handler::Button(*act)));
        named.collect()
    }

    fn pressed(key: &str) -> Done {
        Done::Pressed(key.to_owned())
    }

    #[test]
    fn a_press_just_after_a_change_is_for_what_was_there() {
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("call", 100), ("fold", 0)]), 1000);
        handlers.replace(page(&[("call", 500)]), 2000);
        let soon = 2000 + PRESS_MEANT_BEFORE_MS - 1;
        assert_eq!(handlers.meant(&pressed("call"), soon), Some(100));
        assert_eq!(handlers.meant(&pressed("call"), soon + 1), Some(500));
        // What is gone counts for as long, and then not at all.
        assert_eq!(handlers.meant(&pressed("fold"), soon), Some(0));
        assert_eq!(handlers.meant(&pressed("fold"), soon + 1), None);
        assert_eq!(handlers.meant(&pressed("other"), soon), None);
    }

    #[test]
    fn what_did_not_change_is_not_held_up_and_a_third_page_does_not_start_anew() {
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("plus", 1)]), 0);
        handlers.replace(page(&[("plus", 1)]), 10);
        assert!(handlers.before.is_empty());
        handlers.replace(page(&[("plus", 2)]), 20);
        handlers.replace(page(&[("plus", 3)]), 100);
        let over = 20 + PRESS_MEANT_BEFORE_MS;
        assert_eq!(handlers.meant(&pressed("plus"), over - 1), Some(1));
        assert_eq!(handlers.meant(&pressed("plus"), over), Some(3));
        handlers.replace(page(&[("plus", 3)]), over);
        assert!(handlers.before.is_empty(), "nothing old is kept");
    }

    #[test]
    fn functions_are_compared_by_what_they_say() {
        let toggle = |id: u32| {
            let turned: Of<bool, (u32, bool)> = Box::new(move |on| (id, on));
            HashMap::from([("t".to_owned(), Handler::Toggle(turned))])
        };
        let mut handlers = Handlers::default();
        handlers.replace(toggle(7), 0);
        handlers.replace(toggle(7), 1);
        assert!(handlers.before.is_empty());
        handlers.replace(toggle(8), 2);
        let turned = Done::Turned("t".to_owned(), false);
        assert_eq!(handlers.meant(&turned, 3), Some((7, false)));
        assert_eq!(handlers.meant(&turned, 1000), Some((8, false)));
        // No button is there any more, nor was one.
        assert_eq!(handlers.meant(&pressed("t"), 3), None);
    }

    #[test]
    fn a_neighbour_that_is_gone_is_found_on_the_page_before() {
        let list = |songs: &[&str]| {
            let songs: Vec<String> = songs.iter().map(|song| (*song).to_owned()).collect();
            let keys = songs.clone();
            let moved: OfMove<String> = Box::new(move |song, before| {
                let before = before.map_or("the end", |before| &songs[before]);
                format!("{} before {before}", songs[song])
            });
            let list = Handler::List { moved, keys };
            HashMap::from([("list".to_owned(), list)])
        };
        let mut handlers = Handlers::default();
        handlers.replace(list(&["a", "b", "c"]), 0);
        handlers.replace(list(&["b", "c", "d"]), 9000);
        let moved = |song: &str, before: Option<&str>| {
            let done = Done::MovedTo(song.to_owned(), before.map(str::to_owned));
            handlers.meant(&done, 10_000)
        };
        assert_eq!(moved("d", Some("b")).as_deref(), Some("d before b"));
        assert_eq!(moved("c", None).as_deref(), Some("c before the end"));
        assert_eq!(moved("c", Some("a")).as_deref(), Some("c before a"));
        assert_eq!(moved("x", None), None);
    }
}
