//! The turn of a page: when it asks for one, and what it draws in it.

use std::{
    collections::BTreeSet,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use parties_plugin_api::page::{Element, Node};

use super::{
    super::{
        flights::{Turn, air::Place, reach::Screen},
        pictures::decoding,
        place::stand_alone,
        shown::{MAX_BY_THEMSELVES, Shown},
    },
    Board, lets, locked,
};

impl Board {
    /// How long it is until something is to be drawn. `None` when nothing is.
    fn wait(&self) -> Option<Duration> {
        let now = self.turns.now();
        let is_seen = self.is_seen.load(Ordering::Acquire);
        // What was in the air as the page was hidden comes down all the same: in the
        // first picture of it that is seen again it is at its place.
        let flights = self.flights.wait(is_seen, now);
        if !is_seen {
            return flights;
        }
        if locked(&self.pages).wakes.is_some() {
            return Some(Duration::ZERO);
        }
        let waits = [
            flights,
            self.beats.wait(self.now_ms(), now),
            self.controls.wait(now),
        ];
        waits.into_iter().flatten().min()
    }

    /// Has a turn though the page is the one that is drawn.
    pub fn draws_once_more(self: &Arc<Self>) {
        locked(&self.pages).wakes.get_or_insert_default();
        self.asks_for_turn();
    }

    /// Stands in the line if there is something to draw, or asks again when there
    /// is.
    pub fn asks_for_turn(self: &Arc<Self>) {
        if locked(&self.hand).is_none() {
            return;
        }
        let mut wait = self.wait();
        if wait.is_some_and(|wait| wait.is_zero()) {
            wait = Some(self.turns.ask(self));
        } else {
            lets(self.turns.leave(self));
        }
        if let (Some(hand), Some(wait)) = (&*locked(&self.hand), wait) {
            hand.wakes_after(wait);
        }
    }

    /// The window begins to draw: so does the page, if it has something to draw and
    /// it is its turn. It answers whether something of it is on its way, and it is to be told of the
    /// next picture as well.
    pub fn begins_turn(self: &Arc<Self>) -> bool {
        let is_now = self.wait().is_some_and(|wait| wait.is_zero());
        if is_now && self.turns.take(self) {
            self.draws();
        }
        let moves = self.flights.is_any_on_its_way(self.turns.now());
        if moves {
            self.turns.frame_begins();
        }
        moves
    }

    /// All that the window did for the turn is done.
    pub fn ends_turn(self: &Arc<Self>) {
        self.turns.frame_ends();
        lets(self.turns.end(self));
        self.asks_for_turn();
    }

    pub(in super::super) fn draws(self: &Arc<Self>) {
        let mut pages = locked(&self.pages);
        let before = Arc::clone(&pages.drawn);
        let after = Arc::clone(&pages.newest);
        let mut wakes = pages.wakes.take();
        pages.drawn = Arc::clone(&after);
        drop(pages);
        let now = self.turns.now();
        let moved = self.moves_things(&before, &after, now);
        match &mut wakes {
            Some(wakes) => wakes.adds(moved, &after),
            None => after.wakes_all(moved),
        }
        if let Some(wakes) = wakes {
            let stand = after.at(0).map(stand_alone);
            let root = after.key_at(0).zip(stand);
            if self.root.with_untracked(|had| *had != root) {
                self.root.set(root);
            }
            self.controls.sets(&after.page);
            for key in &wakes.together {
                after.wake(key);
            }
            self.focus.hand_on(&before, &after);
            self.focus.goes_back(&after);
            self.beats.keep(|key| after.spots.contains_key(key));
            self.flights.has_zoomed();
            self.shows_faces_of(&after);
            self.beats.draw_next(wakes.each);
            // The page before is not drawn any more, nor are its pictures.
            decoding::look_after(self);
        } else if self.flights.has_zoomed() {
            self.shows_faces_of(&after);
            let is_member = |node: &Node| matches!(node.element, Element::Avatar(_));
            self.beats.draw_next(after.keys_of(is_member));
        }
        self.settles(&after, now);
        for key in self.beats.turn(self.now_ms(), now) {
            after.wake(&key);
        }
    }

    /// What lies in its scenes is laid out on this screen. What is too large to be faded
    /// as a whole is drawn without that.
    pub fn weighs(self: &Arc<Self>, screen: Screen) {
        let now = self.turns.now();
        let air = self.turns.air();
        let weighed = self.flights.weighs(screen, self.number, now, air);
        self.shown().wakes_all(weighed.pale.into_iter().collect());
        if weighed.asks {
            self.asks_for_turn();
        }
    }

    /// What the person left in the controls gives way to what `drawn` says, where
    /// it is time for that. Each of them has itself drawn for it; of many, all that
    /// they lie in is, and that is one.
    fn settles(&self, drawn: &Shown, now: Instant) {
        let settled = self.controls.settle(drawn, now);
        if settled.len() > MAX_BY_THEMSELVES {
            drawn.wakes_all(settled);
        }
    }

    /// What lies in scenes goes to where `after` has it. Answers with what is to be
    /// drawn for that though its node may be as it was.
    fn moves_things(&self, before: &Shown, after: &Shown, now: Instant) -> BTreeSet<Arc<str>> {
        let is_seen = self.is_seen.load(Ordering::Acquire);
        let place = Place {
            number: self.number,
            nodes: if is_seen { after.page.nodes().len() } else { 0 },
        };
        let turn = Turn {
            shown: after,
            is_seen,
            now,
            place,
            air: self.turns.air(),
        };
        let was_there = |key: &str| before.spots.contains_key(key);
        self.flights.follow(&turn, was_there)
    }
}
