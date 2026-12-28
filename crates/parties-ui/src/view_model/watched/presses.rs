//! Which presses on a button that changes what is watched count.
//!
//! Such a press changes the buttons: another one may be under the pointer or
//! have the keyboard by then, also where the strip gives its place to the
//! tiles of the room or takes it from them. So there is one guard for the
//! strip, the tiles of the room, the way back and the one into a window of its
//! own in the bar of a stream, and the way out of that window on the canvas.
//! Every one of these buttons presses through it
//! ([`ShellModel::changes_watching`]), and the buttons that stand among them
//! drop what these would drop ([`ShellModel::command_if_meant`]):
//!
//! - What follows a press that counted, by the same pointer in the same place
//!   within [`SECOND_PRESS`], is its second half.
//! - What a pointer did not go to it does not press ([`super::pointer`]).
//! - A finger points at nothing before it presses. Its first tap on a tile or
//!   a picture whose buttons are away brings them ([`super::opened`]), and
//!   the next one presses.
//!
//! A key is one press until it is let go, however often the system repeats it.
//! The keyboard may be on any button by then, or in a field, so that is no
//! rule of these buttons: the window hears every key first, and drops one that
//! has pressed ([`ShellModel::has_pressed`]).

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use lurq::app::{
    ctx::{Ctx, Timeout},
    events::{KeyboardEvent, MouseEvent, PointerKind},
};

use super::{ByKey, lock};
use crate::{commands::Command, model::StreamName, view_model::ShellModel};

/// How long after a press its second half may come. An arrow of the strip
/// keeps its place for as long.
pub const SECOND_PRESS: Duration = Duration::from_millis(500);
/// How far from a press another one is in the same place: as far apart as
/// the two of a double click may be.
pub const SAME_PLACE: f32 = 4.0;
/// The same for a finger or a pen, whose two taps never land on one spot.
pub const SAME_PLACE_OF_A_FINGER: f32 = 40.0;
/// How long a tile or a picture stays open that a tap opened.
pub const STAYS_OPEN: Duration = Duration::from_secs(4);

/// A key, as the system reports it.
#[derive(Clone)]
struct Key {
    name: String,
    /// Its place on the keyboard, where the system says it.
    code: String,
}

impl Key {
    fn of(event: &KeyboardEvent) -> Self {
        Self {
            name: event.key.clone(),
            code: event.code.clone(),
        }
    }

    /// With Shift let go before it, a key comes up under another name.
    fn is(&self, other: &Self) -> bool {
        self.name == other.name || (!self.code.is_empty() && self.code == other.code)
    }
}

/// A press of the pointer.
#[derive(Clone, Copy)]
struct Place {
    kind: PointerKind,
    at: (f32, f32),
}

impl Place {
    const fn of(event: &MouseEvent) -> Self {
        Self {
            kind: event.pointer_kind,
            at: (event.x, event.y),
        }
    }

    /// Whether `other` is of another pointer or in another place.
    fn is_left_by(self, other: Self) -> bool {
        let same = match self.kind {
            PointerKind::Mouse => SAME_PLACE,
            PointerKind::Pen | PointerKind::Touch => SAME_PLACE_OF_A_FINGER,
        };
        let apart = (self.at.0 - other.at.0).hypot(self.at.1 - other.at.1);
        self.kind != other.kind || apart > same
    }
}

/// What a press that counted makes of the canvas.
#[derive(Clone, Copy, Default)]
struct Leads {
    /// Whether it leaves a stream there.
    has_canvas: bool,
    /// The stream it is about, and whether that is watched then.
    stream: Option<(StreamName, bool)>,
}

/// The last presses that counted, as long as something may follow them.
#[derive(Default)]
struct Counted {
    pointer: Option<Place>,
    /// The keys that pressed, until each is let go; none of them twice.
    keys: Vec<Key>,
    /// The key that went down last, until it presses or is let go.
    down: Option<Key>,
    leads: Leads,
    /// Whether the last of them is the keyboard's.
    by_key: bool,
}

impl Counted {
    fn is_followed_by(&self, event: &MouseEvent) -> bool {
        // Another key than those that pressed: the window drops these.
        let by_a_key = event.from_keyboard && self.down.is_some();
        let same_place = |press: Place| !press.is_left_by(Place::of(event));
        !by_a_key && self.pointer.is_some_and(same_place)
    }

    fn count(&mut self, event: &MouseEvent, leads: Leads) {
        (self.leads, self.by_key) = (leads, event.from_keyboard);
        // A tool may press as the keyboard does with no key down: nothing
        // would ever let that go.
        match self.down.take_if(|_| event.from_keyboard) {
            Some(key) => self.keys.push(key),
            None => self.pointer = Some(Place::of(event)),
        }
    }
}

/// The guard of a window.
#[derive(Default)]
pub(super) struct Presses {
    counted: Arc<Mutex<Counted>>,
    /// Forgets the press of the pointer. The window has the clock for it.
    ends: Mutex<Option<Timeout>>,
}

impl Presses {
    /// `event` counts, a press that `leads` somewhere: it is what the next is
    /// held against. One that does not count changes nothing here.
    fn counts(&self, event: &MouseEvent, leads: Leads) {
        lock(&self.counted).count(event, leads);
        if let Some(ends) = &*lock(&self.ends) {
            ends.restart();
        }
    }

    /// The pointer is where `event` says: one that went elsewhere means what it
    /// presses next.
    pub(super) fn pointer_moved(&self, event: &MouseEvent) {
        let now = Place::of(event);
        let mut counted = lock(&self.counted);
        counted.pointer.take_if(|press| press.is_left_by(now));
    }

    /// What the pointer itself pressed just now, where that was the last press
    /// that counted.
    fn just_pointed(&self) -> Option<Leads> {
        let counted = lock(&self.counted);
        (counted.pointer.is_some() && !counted.by_key).then_some(counted.leads)
    }
}

/// The stream `command` is about, and whether it is watched after it.
const fn outcome(command: &Command) -> Option<(StreamName, bool)> {
    match command {
        Command::WatchStream(owner, source) => Some(((*owner, *source), true)),
        Command::AddStream(name) | Command::ReturnStream(name) => Some((*name, true)),
        Command::LeaveStream(name) => Some((*name, false)),
        _ => None,
    }
}

impl ShellModel {
    /// The answer to a press of a button that changes what is watched:
    /// [`Self::command`] for every press that counts, and nothing for the
    /// others.
    pub(crate) fn changes_watching(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        let stream = outcome(&command);
        move |event: MouseEvent| {
            if !model.is_meant(&event, false) {
                event.stop_propagation();
                return;
            }
            let has_canvas = match &command {
                Command::LeaveStream(name) | Command::PopOutStream(name) => {
                    model.canvas().iter().any(|other| other != name)
                }
                _ => true,
            };
            let watched = &model.inner.watched;
            watched.presses.counts(&event, Leads { has_canvas, stream });
            model.close_opened(|_| true);
            let by_key = stream.filter(|_| event.from_keyboard);
            *watched.by_key() = by_key.map(|(stream, watched)| ByKey { stream, watched });
            model.command(command.clone())(event);
        }
    }

    /// The answer to a press of a button that stands among those and changes
    /// something else: [`Self::command`], unless it is one that would not count
    /// there.
    pub(crate) fn command_if_meant(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        self.guarded_command(command, false)
    }

    /// The same for a button that lies on a picture and not in its bar: that
    /// the buttons of the bar became others is nothing to it.
    pub(crate) fn command_beside_bar(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        self.guarded_command(command, true)
    }

    fn guarded_command(
        &self,
        command: Command,
        beside_bar: bool,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        move |event: MouseEvent| {
            if model.is_meant(&event, beside_bar) {
                let pointer = &model.inner.watched.pointer;
                pointer.pressed(!event.from_keyboard);
                model.command(command.clone())(event);
            } else {
                event.stop_propagation();
            }
        }
    }

    /// The answer to a double click on the picture of `stream`, which is the
    /// button "Full screen". What lies on the picture may wait for a move, and
    /// the picture be the one the pointer went to still.
    pub(crate) fn double_click_if_meant(
        &self,
        stream: StreamName,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        move |event: MouseEvent| {
            let went_to = model.inner.watched.pointer.went_to(stream);
            if model.is_meant(&event, false) || went_to && !model.follows_a_press(&event) {
                model.pointer_goes_to(stream);
                model.command(command.clone())(event);
            }
        }
    }

    /// Whether `event` is a press of what the pointer went to, and no second
    /// half of another; `beside_bar` for one on a picture and not on its bar.
    fn is_meant(&self, event: &MouseEvent, beside_bar: bool) -> bool {
        // A finger that lifted rests nowhere.
        let points = !event.from_keyboard && event.pointer_kind != PointerKind::Touch;
        let waits = points && self.inner.watched.pointer.waits(beside_bar);
        !waits && !self.follows_a_press(event)
    }

    /// Whether the pointer pressed just now, and what it pressed leaves streams
    /// on the canvas or, without `has_canvas`, none.
    pub(crate) fn just_pointed(&self, has_canvas: bool) -> bool {
        let leads = self.inner.watched.presses.just_pointed();
        leads.is_some_and(|leads| leads.has_canvas == has_canvas)
    }

    /// Whether the pointer pressed just now what makes `stream` one that is
    /// `watched`, or not.
    pub(crate) fn just_pointed_at(&self, stream: StreamName, watched: bool) -> bool {
        let leads = self.inner.watched.presses.just_pointed();
        leads.is_some_and(|leads| leads.stream == Some((stream, watched)))
    }

    /// Whether `event` is the second half of a press that counted.
    pub(crate) fn follows_a_press(&self, event: &MouseEvent) -> bool {
        lock(&self.inner.watched.presses.counted).is_followed_by(event)
    }

    /// Gives the guard the clock of the window.
    pub(crate) fn time_presses(&self, ctx: &mut Ctx) {
        let presses = &self.inner.watched.presses;
        let counted = Arc::clone(&presses.counted);
        let ends = ctx.create_timeout(SECOND_PRESS, move || lock(&counted).pointer = None);
        *lock(&presses.ends) = Some(ends);
    }

    /// A key went down, or is repeated by the system while it is held. Returns
    /// whether it has had its press since it did: it presses nothing else in
    /// the window then, whatever has the keyboard by now.
    pub(crate) fn has_pressed(&self, event: &KeyboardEvent) -> bool {
        let mut counted = lock(&self.inner.watched.presses.counted);
        let key = Key::of(event);
        let spent = counted.keys.iter().any(|pressed| pressed.is(&key));
        if !spent {
            counted.down = Some(key);
        }
        spent
    }

    /// The key that made `event`, where one did, has had its press: it presses
    /// nothing else until it is let go.
    pub(crate) fn spend_key(&self, event: &MouseEvent) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        if let Some(key) = counted.down.take_if(|_| event.from_keyboard) {
            counted.keys.push(key);
        }
    }

    /// A key came up.
    pub(crate) fn key_let_go(&self, event: &KeyboardEvent) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        let key = Key::of(event);
        counted.down.take_if(|down| down.is(&key));
        counted.keys.retain(|pressed| !pressed.is(&key));
    }

    /// The window has the keyboard no more, and will not hear of a key that
    /// comes up.
    pub(crate) fn let_go_of_keys(&self) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        counted.down = None;
        counted.keys.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_and_a_pen_have_more_room_for_the_same_place_than_a_mouse() {
        let press = |kind, x| Place { kind, at: (x, 0.0) };
        let left = |kind, x| press(kind, 0.0).is_left_by(press(kind, x));
        assert!(!left(PointerKind::Mouse, SAME_PLACE));
        assert!(left(PointerKind::Mouse, SAME_PLACE + 0.1));
        for kind in [PointerKind::Touch, PointerKind::Pen] {
            assert!(!left(kind, SAME_PLACE_OF_A_FINGER));
            assert!(left(kind, SAME_PLACE_OF_A_FINGER + 0.1));
        }
        assert!(press(PointerKind::Mouse, 0.0).is_left_by(press(PointerKind::Touch, 0.0)));
    }
}
