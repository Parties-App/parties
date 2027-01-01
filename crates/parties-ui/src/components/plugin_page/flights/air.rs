//! How much of the scenes may be in the air at once, and how much may be faded as
//! a whole. Each that moves is work for the window in every frame, and each that is
//! faded as a whole is a picture of its own for the graphics card, as large as it
//! is drawn. So both have a bound for one page and another for all that are open,
//! and for what finds no room the page comes at once.
//!
//! In a frame in which one thing moves the window goes through all there is, what
//! stands still included. So nothing sets off while the pages that are seen have more
//! than [`MAX_BESIDE`] nodes together.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use super::{super::board::locked, Course};

/// So many things of one page travel at once.
pub(in super::super) const MAX_MOVING: usize = 256;
/// So many of all pages together.
const MAX_MOVING_IN_ALL: usize = 512;
/// So many nodes the pages that are seen have at most while something of them sets
/// off: a full page and half of another.
const MAX_BESIDE: usize = 3_000;
/// So many things of one page are faded as a whole, at rest or on their way.
pub(in super::super) const MAX_FADED: usize = 64;
/// So many of all pages together.
const MAX_FADED_IN_ALL: usize = 256;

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
    /// When each needs no picture of its own any more. `None` for what is pale where
    /// it stands.
    faded: Vec<Option<Instant>>,
}

/// A page among the others.
#[derive(Clone, Copy)]
pub(in super::super) struct Place {
    /// Of its board.
    pub number: u64,
    /// How many there are on it, and none if nobody sees it.
    pub nodes: usize,
}

/// What is left for one page.
pub(in super::super) struct Room {
    moving: usize,
    faded: usize,
}

impl Air {
    /// The room of a page beside that of what stays on it.
    pub fn room<'a>(
        &self,
        Place { number, nodes }: Place,
        now: Instant,
        stays: impl Iterator<Item = &'a Course>,
    ) -> Room {
        let all = locked(&self.0);
        let is_on = |ends: &&Option<Instant>| ends.is_none_or(|ends| ends > now);
        let others = || all.iter().filter(|(one, _)| **one != number);
        let moving = others().map(|(_, used)| used.moving.iter().filter(is_on).count());
        let faded = others().map(|(_, used)| used.faded.iter().filter(is_on).count());
        let left =
            |in_all: usize, others: usize, most: usize| in_all.saturating_sub(others).min(most);
        let nodes = nodes + others().map(|(_, used)| used.nodes).sum::<usize>();
        let moving = left(MAX_MOVING_IN_ALL, moving.sum(), MAX_MOVING);
        let mut room = Room {
            moving: if nodes > MAX_BESIDE { 0 } else { moving },
            faded: left(MAX_FADED_IN_ALL, faded.sum(), MAX_FADED),
        };
        for course in stays {
            room.moving = room.moving.saturating_sub(course.is_moving(now).into());
            room.faded = room.faded.saturating_sub(course.has_layer.into());
        }
        room
    }

    /// The page has these from now on.
    pub fn takes<'a>(
        &self,
        Place { number, nodes }: Place,
        courses: impl Iterator<Item = &'a Course>,
    ) {
        let mut used = Used {
            nodes,
            ..Used::default()
        };
        for course in courses {
            if course.waits {
                used.moving.push(None);
            } else if let Some(flight) = course.moves {
                used.moving.push(Some(flight.ends()));
            }
            if course.has_layer {
                let is_pale = course.seen < 1.0 || course.waits;
                let ends = course.fades.map(|flight| flight.ends());
                used.faded.push(ends.filter(|_| !is_pale));
            }
        }
        locked(&self.0).insert(number, used);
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
}

impl Room {
    pub fn takes_flight(&mut self) -> bool {
        takes(&mut self.moving)
    }

    pub fn gives_flight_back(&mut self) {
        self.moving += 1;
    }

    pub fn takes_layer(&mut self) -> bool {
        takes(&mut self.faded)
    }

    pub fn gives_layer_back(&mut self) {
        self.faded += 1;
    }
}

fn takes(left: &mut usize) -> bool {
    let has_some = *left > 0;
    *left = left.saturating_sub(1);
    has_some
}
