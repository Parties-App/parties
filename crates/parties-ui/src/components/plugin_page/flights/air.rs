//! How much of the scenes may be in the air at once, and how much may be faded as
//! a whole. Each that moves is work for the window in every frame, and each that is
//! faded as a whole is a picture of its own for the graphics card, as large as it
//! is drawn. So both have a bound for one page and another for all that are open,
//! the pictures have one for what they take together ([`MAX_FADED_BYTES`]), and for
//! what finds no room the page comes at once.
//!
//! In a frame in which one thing moves the window goes through all there is, what
//! stands still included. So nothing sets off while the pages that are seen have more
//! than [`MAX_BESIDE`] nodes together, and what is on its way then comes to no other
//! place but at once.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use super::{super::board::locked, course::Course};

/// So many things of one page are in the air at once.
pub(in super::super) const MAX_MOVING: usize = 256;
/// So many of all pages together.
pub(super) const MAX_MOVING_IN_ALL: usize = 512;
/// So many nodes the pages that are seen have at most while something of them sets
/// off: a full page and half of another.
pub(super) const MAX_BESIDE: usize = 3_000;
/// So many things of one page are faded as a whole, at rest or on their way.
pub(in super::super) const MAX_FADED: usize = 64;
/// So many of all pages together.
pub(super) const MAX_FADED_IN_ALL: usize = 256;
/// What the pictures of all pages together take at most that one picture of the window
/// needs: one of 3,840 by 2,160 is covered with them eight times. Nine seats and a deck
/// of cards take less than half of it there.
///
/// It is not what the graphics card holds. The toolkit keeps a texture that nothing is
/// drawn into for 120 further pictures of the window, and while that stands still until
/// it has drawn these: when pages change, or the window gets another size, there is more
/// for a while. What is on its way to another size has no picture, or it would leave one
/// behind at every step, and nor has what is cut by an edge. The rest is not counted.
/// Which texture a thing has the toolkit decides in each picture anew, among the layers of
/// the whole window, and a page hears of no picture it did not ask for. To hold room back
/// for so long the window would have to draw for nothing, and things would go to and fro
/// between both ways of being pale.
pub(super) const MAX_FADED_BYTES: usize = 256 * 1024 * 1024;

/// What the pages that take turns with each other have in the air, by the numbers of
/// their boards. Every copy is the same.
#[derive(Clone, Default)]
pub(in super::super) struct Air(Arc<Mutex<HashMap<u64, Used>>>);

#[derive(Default)]
struct Used {
    /// How many there are on it, if anybody sees it.
    nodes: usize,
    /// When each is at its place. `None` for what sets off with the next turn.
    moving: Vec<Option<Instant>>,
    faded: Vec<Faded>,
}

/// Something with a picture of its own.
struct Faded {
    /// When it needs that no more. `None` for what is pale where it stands.
    ends: Option<Instant>,
    bytes: usize,
}

/// A page among the others.
#[derive(Clone, Copy)]
pub(in super::super) struct Place {
    /// Of its board.
    pub number: u64,
    /// How many there are on it, and none if nobody sees it.
    pub nodes: usize,
}

/// What one page can have of something, and has.
#[derive(Clone, Copy, Debug)]
struct Share {
    most: usize,
    taken: usize,
}

/// What is left for one page.
pub(in super::super) struct Room {
    moving: Share,
    faded: Share,
    bytes: Share,
}

impl Air {
    /// The room of a page, in which what stays on it has what it had.
    pub fn room<'a>(
        &self,
        Place { number, nodes }: Place,
        now: Instant,
        stays: impl Iterator<Item = &'a Course>,
    ) -> Room {
        let all = locked(&self.0);
        let others = || all.iter().filter(|(one, _)| **one != number);
        let moving = others().flat_map(|(_, used)| &used.moving);
        let moving = moving.filter(|ends| is_on(**ends, now)).count();
        let faded = others().flat_map(|(_, used)| &used.faded);
        let faded: Vec<_> = faded.filter(|one| is_on(one.ends, now)).collect();
        let bytes = faded.iter().map(|one| one.bytes).sum();
        let nodes = nodes + others().map(|(_, used)| used.nodes).sum::<usize>();
        let is_crowded = nodes > MAX_BESIDE;
        let in_air = if is_crowded { 0 } else { MAX_MOVING };
        let mut room = Room {
            moving: Share::beside(moving, MAX_MOVING_IN_ALL, in_air),
            faded: Share::beside(faded.len(), MAX_FADED_IN_ALL, MAX_FADED),
            bytes: Share::beside(bytes, MAX_FADED_BYTES, MAX_FADED_BYTES),
        };
        for course in stays {
            room.moving.taken += usize::from(course.is_in_air(now));
            if course.has_layer {
                room.faded.taken += 1;
                room.bytes.taken += course.bytes;
            }
        }
        room
    }

    /// The page has these from now on.
    pub fn takes<'a>(&self, place: Place, courses: impl Iterator<Item = &'a Course>) {
        let mut used = Used {
            nodes: place.nodes,
            ..Used::default()
        };
        for course in courses {
            if course.waits {
                used.moving.push(None);
            } else if let Some(ends) = course.ends() {
                used.moving.push(Some(ends));
            }
            used.faded.extend(Faded::of(course));
        }
        locked(&self.0).insert(place.number, used);
    }

    /// The pictures of its own that the page has are these, and nothing else of it is
    /// another.
    pub fn weighs<'a>(&self, number: u64, courses: impl Iterator<Item = &'a Course>) {
        if let Some(used) = locked(&self.0).get_mut(&number) {
            used.faded = courses.filter_map(Faded::of).collect();
        }
    }

    /// Nobody sees it, and the window does not draw it in any picture. What is faded
    /// in it keeps its room: it is there again as soon as the page is.
    pub fn hides(&self, number: u64) {
        if let Some(used) = locked(&self.0).get_mut(&number) {
            used.nodes = 0;
        }
    }

    /// Nothing shows it any more.
    pub fn leaves(&self, number: u64) {
        locked(&self.0).remove(&number);
    }

    /// What each of the pictures takes at `now`, of the pages of which this holds.
    pub fn bytes(&self, now: Instant, is_one: impl Fn(u64) -> bool) -> Vec<usize> {
        let all = locked(&self.0);
        let pages = all.iter().filter(|(number, _)| is_one(**number));
        let faded = pages.flat_map(|(_, used)| &used.faded);
        let faded = faded.filter(|one| is_on(one.ends, now));
        faded.map(|one| one.bytes).collect()
    }
}

/// Whether what ends then, if it does, goes on after `now`.
fn is_on(ends: Option<Instant>, now: Instant) -> bool {
    ends.is_none_or(|ends| ends > now)
}

impl Faded {
    fn of(course: &Course) -> Option<Self> {
        let is_pale = course.seen < 1.0 || course.waits;
        course.has_layer.then(|| Self {
            ends: course
                .fades
                .map(|flight| flight.ends())
                .filter(|_| !is_pale),
            bytes: course.bytes,
        })
    }
}

impl Share {
    /// What `others` leave of so much `in_all`, and no more than `most`.
    fn beside(others: usize, in_all: usize, most: usize) -> Self {
        Self {
            most: in_all.saturating_sub(others).min(most),
            taken: 0,
        }
    }

    fn has(self, more: usize) -> bool {
        self.taken + more <= self.most
    }
}

impl Room {
    /// Whether something sets off. What `is_in_air` is, has its place there and keeps
    /// it: but where nothing may set off at all, that does not either.
    pub fn takes_off(&mut self, is_in_air: bool) -> bool {
        if is_in_air {
            return self.moving.most > 0 && self.moving.taken <= self.moving.most;
        }
        let has_room = self.moving.has(1);
        self.moving.taken += usize::from(has_room);
        has_room
    }

    /// One that was in the air is there.
    pub fn lands(&mut self) {
        self.moving.taken = self.moving.taken.saturating_sub(1);
    }

    pub fn takes_layer(&mut self, bytes: usize) -> bool {
        let has_room = self.faded.has(1) && self.bytes.has(bytes);
        if has_room {
            self.faded.taken += 1;
            self.bytes.taken += bytes;
        }
        has_room
    }

    pub fn gives_layer_back(&mut self, bytes: usize) {
        self.faded.taken = self.faded.taken.saturating_sub(1);
        self.bytes.taken = self.bytes.taken.saturating_sub(bytes);
    }
}
