//! What it means when somebody does something on a page. The client says the
//! key of the node, and the plugin hears the value it gave that node.

use std::collections::{HashMap, VecDeque};

/// How old the page is that what is done counts for, in milliseconds.
///
/// Nobody reacts to what is new within this time. So a press means what its
/// button meant on the page of so long ago, however many pages came since, and
/// one on a button that was not there yet means nothing. It is found by the key
/// of the button, and not by where the button lay: see
/// [`Node::key`](super::Node::key).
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

impl<A: Clone> Handler<A> {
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
}

/// What everything on a page means, by the keys.
type Meanings<A> = HashMap<String, Handler<A>>;

/// What everything means on the page there is, and on those somebody may still
/// act on.
pub(super) struct Handlers<A> {
    /// Each with the time it was made, the oldest in front: the last that is
    /// old enough to have been seen, and all since. A client asks for 30 in a
    /// second at most, so there are few.
    pages: VecDeque<(u64, Meanings<A>)>,
}

impl<A> Default for Handlers<A> {
    fn default() -> Self {
        Self {
            pages: VecDeque::new(),
        }
    }
}

impl<A: Clone> Handlers<A> {
    /// There is a new page.
    pub(super) fn replace(&mut self, new: Meanings<A>, now_ms: u64) {
        self.pages.push_back((now_ms, new));
        self.forget(now_ms);
    }

    /// What it means that this was done. None for a node that was not there,
    /// and for what the plugin does not want to hear.
    pub(super) fn meant(&mut self, done: &Done, now_ms: u64) -> Option<A> {
        self.forget(now_ms);
        if matches!(done, Done::MovedTo(..)) {
            // Whoever moves a thing holds it for longer than all of these are
            // old, and the neighbours come and go meanwhile.
            let lists = self.pages.iter().flat_map(|(_, page)| page.values());
            return lists.filter_map(|list| list.meant(done)).next();
        }
        let seen = self.pages.front();
        let (_, seen) = seen.filter(|(made, _)| is_seen(*made, now_ms))?;
        seen.get(done.key())?.meant(done)
    }

    /// Leaves the last page that was seen, and those since.
    fn forget(&mut self, now_ms: u64) {
        // The clock of the party can be set back. No page is of tomorrow then.
        for (made, _) in &mut self.pages {
            *made = now_ms.min(*made);
        }
        let is_next_seen = |(made, _): &(u64, Meanings<A>)| is_seen(*made, now_ms);
        while self.pages.get(1).is_some_and(is_next_seen) {
            self.pages.pop_front();
        }
    }

    /// Somebody has looked at the page there is for long enough.
    #[cfg(not(target_family = "wasm"))]
    pub(super) fn see(&mut self) {
        let newest = self.pages.pop_back();
        self.pages = newest.map(|(_, page)| (0, page)).into_iter().collect();
    }
}

/// Whether a page that was made then can have been seen by now.
fn is_seen(made_ms: u64, now_ms: u64) -> bool {
    made_ms.saturating_add(PRESS_MEANT_BEFORE_MS) <= now_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEN: u64 = PRESS_MEANT_BEFORE_MS;

    fn page(buttons: &[(&str, u32)]) -> Meanings<u32> {
        let buttons = buttons.iter();
        let named = buttons.map(|(key, act)| ((*key).to_owned(), Handler::Button(*act)));
        named.collect()
    }

    fn pressed(key: &str) -> Done {
        Done::Pressed(key.to_owned())
    }

    #[test]
    fn a_press_is_for_the_page_that_was_seen_however_many_came_since() {
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("call", 100), ("fold", 0)]), 1000);
        handlers.replace(page(&[("call", 500)]), 2000);
        handlers.replace(page(&[("call", 900)]), 2000 + SEEN - 50);
        let mut meant = |key, at| handlers.meant(&pressed(key), at);
        assert_eq!(meant("call", 2000 + SEEN - 1), Some(100));
        assert_eq!(meant("fold", 2000 + SEEN - 1), Some(0));
        assert_eq!(meant("other", 2000 + SEEN - 1), None);
        // The second page is seen now, and the third is not.
        assert_eq!(meant("call", 2000 + SEEN), Some(500));
        assert_eq!(meant("fold", 2000 + SEEN), None);
        assert_eq!(meant("call", 2000 + SEEN * 2 - 51), Some(500));
        assert_eq!(meant("call", 2000 + SEEN * 2 - 50), Some(900));
    }

    /// The button of a dialog that opens, or one that takes the place of
    /// another.
    #[test]
    fn a_press_on_what_was_not_there_means_nothing() {
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("call", 100)]), 1000);
        handlers.replace(page(&[("all in", 9000)]), 2000);
        assert_eq!(handlers.meant(&pressed("all in"), 2000 + SEEN - 1), None);
        let seen = handlers.meant(&pressed("all in"), 2000 + SEEN);
        assert_eq!(seen, Some(9000));
        // Nobody has seen the first page of all either.
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("call", 100)]), 1000);
        assert_eq!(handlers.meant(&pressed("call"), 1000 + SEEN - 1), None);
        assert_eq!(handlers.meant(&pressed("call"), 1000 + SEEN), Some(100));
    }

    #[test]
    fn no_page_is_kept_that_nobody_can_act_on() {
        let mut handlers = Handlers::default();
        for at in 0..100 {
            handlers.replace(page(&[("plus", 1)]), at * 40);
            assert!(handlers.pages.len() <= 6, "{}", handlers.pages.len());
        }
        handlers.replace(page(&[("plus", 1)]), 100_000);
        assert_eq!(handlers.pages.len(), 2);
    }

    /// The clock of the party is that of the server, which can be set.
    #[test]
    fn a_clock_that_goes_back_keeps_nobody_from_pressing() {
        let mut handlers = Handlers::default();
        handlers.replace(page(&[("call", 100)]), 1_000_000);
        assert_eq!(handlers.meant(&pressed("call"), 5000), None);
        assert_eq!(handlers.meant(&pressed("call"), 5000 + SEEN), Some(100));
        handlers.replace(page(&[("call", 500)]), 1000);
        handlers.replace(page(&[("call", 900)]), 1000 + SEEN);
        let seen = handlers.meant(&pressed("call"), 1000 + SEEN);
        assert_eq!(seen, Some(500));
    }

    #[test]
    fn what_another_kind_of_thing_meant_is_not_what_was_done() {
        let turned: Of<bool, u32> = Box::new(u32::from);
        let toggle = HashMap::from([("t".to_owned(), Handler::Toggle(turned))]);
        let mut handlers = Handlers::default();
        handlers.replace(toggle, 0);
        handlers.replace(page(&[("t", 7)]), 1000);
        let turned = Done::Turned("t".to_owned(), true);
        assert_eq!(handlers.meant(&turned, 1001), Some(1));
        assert_eq!(handlers.meant(&pressed("t"), 1001), None);
    }

    #[test]
    fn a_neighbour_that_came_or_went_just_now_is_found() {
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
        // Another page for something else, before the thing is let go.
        handlers.replace(list(&["b", "c", "d"]), 9050);
        let mut moved = |song: &str, before: Option<&str>, at| {
            let done = Done::MovedTo(song.to_owned(), before.map(str::to_owned));
            handlers.meant(&done, at)
        };
        let soon = 9000 + SEEN - 1;
        assert_eq!(moved("d", Some("b"), soon).as_deref(), Some("d before b"));
        assert_eq!(moved("c", None, soon).as_deref(), Some("c before the end"));
        assert_eq!(moved("c", Some("a"), soon).as_deref(), Some("c before a"));
        assert_eq!(moved("x", None, soon), None);
        assert_eq!(moved("c", Some("a"), soon + 1), None);
    }
}
