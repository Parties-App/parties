//! What the pointer points at. A press means what the pointer went to.
//!
//! What comes under a pointer that rests, what moves there and a button there
//! that begins to do something else are nothing it went to, unless its own
//! press did that. The toolkit says that the pointer entered what comes there,
//! and that is no reason to show or to do anything. So the pointer waits for a
//! move then, however little, or for a turn of the wheel: nothing under it
//! shows its buttons, and it presses none of those that change what is watched
//! ([`super::presses`]).
//!
//! It is one wait for the whole window ([`ShellModel::waits_for_a_move`]). It
//! begins where things are laid out: in the room, the strip, the canvas and
//! the bar of a stream.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::events::{MouseEvent, PointerKind},
    core::{ElementRef, Signal},
};

use super::lock;
use crate::{
    model::StreamName,
    view_model::{ShellModel, set_if_changed},
};

/// Whether `at` is on what is drawn at `place`.
pub(super) fn lies_on(place: &ElementRef, at: (f32, f32)) -> bool {
    let bounds = place.bounds();
    place.is_attached()
        && (bounds.x..bounds.x + bounds.width).contains(&at.0)
        && (bounds.y..bounds.y + bounds.height).contains(&at.1)
}

/// What a pointer that rests did not go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waits {
    /// It went to what is under it.
    No,
    /// The buttons in the bar of the stream under it, which begin to do
    /// something else. What else lies on that picture is what it was, and
    /// where it was.
    ForTheBar,
    /// Anything under it.
    ForAll,
}

/// The pointer of a window.
pub(super) struct Pointer {
    waits: Signal<Waits>,
    /// Where it last was. The toolkit reports a move also when nothing but
    /// what is under the pointer changed.
    last: Mutex<Option<(f32, f32)>>,
    /// It hovers: a mouse does, and a finger that comes to press does not.
    hovers: AtomicBool,
    /// Where a pen last was, while it is there.
    pen: Mutex<Option<(f32, f32)>>,
    /// It pressed a button that stays there and says something else then, and
    /// did not move since.
    pressed: AtomicBool,
    /// The picture it went to with its last move, or that its own press
    /// brought under it since.
    picture: Mutex<Option<StreamName>>,
}

impl Pointer {
    pub(super) fn new() -> Self {
        Self {
            waits: Signal::new(Waits::No),
            last: Mutex::default(),
            hovers: AtomicBool::new(false),
            pen: Mutex::default(),
            pressed: AtomicBool::new(false),
            picture: Mutex::default(),
        }
    }

    /// Whether a button under it that may be another one by now waits for it to
    /// move; `beside_bar` for one on a picture that is not in its bar.
    pub(super) fn waits(&self, beside_bar: bool) -> bool {
        match self.waits.get_untracked() {
            Waits::No => false,
            Waits::ForTheBar => !beside_bar,
            Waits::ForAll => true,
        }
    }

    pub(super) fn hovers(&self) -> bool {
        self.hovers.load(Ordering::Relaxed)
    }

    /// The pointer is reported at `at`.
    pub(super) fn moved_to(&self, kind: PointerKind, at: (f32, f32)) {
        let hovers = match kind {
            PointerKind::Mouse => true,
            // One that comes to tap says so with a move too, and only with one.
            PointerKind::Pen => {
                let came = lock(&self.pen).replace(at);
                came.is_some_and(|before| before != at || self.hovers())
            }
            PointerKind::Touch => false,
        };
        self.hovers.store(hovers, Ordering::Relaxed);
        if lock(&self.last).replace(at) != Some(at) {
            set_if_changed(&self.waits, Waits::No);
            self.pressed(false);
            *lock(&self.picture) = None;
        }
    }

    /// It left the window, or the finger and the pen the screen.
    pub(super) fn left(&self) {
        *lock(&self.last) = None;
        // A mouse that comes back hovers from the start.
        if lock(&self.pen).take().is_some() {
            self.hovers.store(false, Ordering::Relaxed);
        }
    }

    /// Whether it went to the picture of `stream`.
    pub(super) fn went_to(&self, stream: StreamName) -> bool {
        *lock(&self.picture) == Some(stream)
    }

    /// The last press of a button that stays is the pointer's, or not.
    pub(super) fn pressed(&self, by_pointer: bool) {
        self.pressed.store(by_pointer, Ordering::Relaxed);
    }
}

/// A stream, and where its tile or its picture is drawn.
pub(crate) type Drawn = (StreamName, (f32, f32, f32, f32));

/// What was under the pointer before something is laid out anew, until it is.
#[derive(Default)]
pub(crate) struct Stood(Mutex<Option<Option<Drawn>>>);

impl Stood {
    /// `under` is there by now, and all of it is about to be laid out anew.
    pub(crate) fn before(&self, under: Option<Drawn>) {
        lock(&self.0).get_or_insert(under);
    }

    /// Whether what is there once that is done, `under`, is something else or
    /// stands elsewhere. A tile that stayed in its place goes on.
    pub(crate) fn changed(&self, under: impl FnOnce() -> Option<Drawn>) -> bool {
        let before = lock(&self.0).take();
        before.is_some_and(|before| before != under())
    }
}

impl ShellModel {
    /// The pointer is reported at the place of `event`; returns whether it
    /// hovers. One that went elsewhere means what it presses next.
    pub(crate) fn pointer_moved(&self, event: &MouseEvent) -> bool {
        let watched = &self.inner.watched;
        self.pointer_of_main_moved(event);
        self.pointer_leaves_page_press(event);
        let pointer = &watched.pointer;
        pointer.moved_to(event.pointer_kind, (event.x, event.y));
        pointer.hovers()
    }

    /// [`Pointer::left`] of the main window.
    pub(crate) fn pointer_left(&self) {
        self.inner.watched.pointer.left();
    }

    /// Whether there is a pointer that hovers.
    pub(crate) fn pointer_hovers(&self) -> bool {
        self.inner.watched.pointer.hovers()
    }

    /// Whether what is under the pointer is nothing it went to. Whoever draws
    /// what shows with the pointer reads it.
    pub(crate) fn waits_for_a_move(&self) -> bool {
        self.inner.watched.pointer.waits.get() != Waits::No
    }

    pub(crate) fn wait_for_a_move(&self) {
        set_if_changed(&self.inner.watched.pointer.waits, Waits::ForAll);
    }

    /// The pointer is over a picture whose bar has other buttons now, and
    /// nothing else on it changed.
    pub(crate) fn bar_waits_for_a_move(&self) {
        let waits = &self.inner.watched.pointer.waits;
        if waits.get_untracked() == Waits::No {
            waits.set(Waits::ForTheBar);
        }
    }

    /// [`Self::pointer_moved`] over the picture of `stream`, where nothing lies
    /// on it.
    pub(crate) fn pointer_moved_over(&self, event: &MouseEvent, stream: StreamName) {
        self.pointer_moved(event);
        if !self.inner.watched.pointer.waits(false) {
            self.pointer_goes_to(stream);
        }
    }

    /// The picture of `stream` is under the pointer by its own doing. What lies
    /// on the picture may wait for a move all the same.
    pub(crate) fn pointer_goes_to(&self, stream: StreamName) {
        *lock(&self.inner.watched.pointer.picture) = Some(stream);
    }

    /// The buttons under the pointer say something else now: whether its own
    /// press brought that. One press answers for one change.
    pub(crate) fn pointer_changed_it(&self) -> bool {
        let pressed = &self.inner.watched.pointer.pressed;
        pressed.swap(false, Ordering::Relaxed)
    }

    /// The hand on the pointer turned what is under it: what comes there is
    /// what it went to.
    pub(crate) fn turned_by_hand(&self) {
        set_if_changed(&self.inner.watched.pointer.waits, Waits::No);
    }

    /// Which of the streams that are drawn at `places` is under a pointer that
    /// rests, and where that is.
    pub(crate) fn under_pointer<'a>(
        &self,
        places: impl IntoIterator<Item = (StreamName, &'a ElementRef)>,
    ) -> Option<Drawn> {
        let pointer = &self.inner.watched.pointer;
        let at = lock(&pointer.last).filter(|_| pointer.hovers())?;
        let mut places = places.into_iter();
        let (stream, place) = places.find(|(_, place)| lies_on(place, at))?;
        let bounds = place.bounds();
        Some((stream, (bounds.x, bounds.y, bounds.width, bounds.height)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_that_waits_points_again_once_it_is_in_another_place() {
        let pointer = Pointer::new();
        pointer.moved_to(PointerKind::Mouse, (1.0, 1.0));
        assert!(!pointer.waits(false));
        pointer.waits.set(Waits::ForAll);
        pointer.moved_to(PointerKind::Mouse, (1.0, 1.0));
        assert!(pointer.waits(false));
        pointer.moved_to(PointerKind::Mouse, (1.0, 1.5));
        assert!(!pointer.waits(false));
    }

    #[test]
    fn what_lies_beside_the_bar_waits_for_what_came_and_not_for_the_bar() {
        let pointer = Pointer::new();
        for (waits, bar, beside) in [
            (Waits::No, false, false),
            (Waits::ForTheBar, true, false),
            (Waits::ForAll, true, true),
        ] {
            pointer.waits.set(waits);
            assert_eq!([pointer.waits(false), pointer.waits(true)], [bar, beside]);
        }
    }

    #[test]
    fn a_pen_hovers_once_it_moved_and_a_finger_never_does() {
        let pointer = Pointer::new();
        for (kind, x, hovers) in [
            (PointerKind::Pen, 1.0, false),
            (PointerKind::Pen, 2.0, true),
            (PointerKind::Touch, 3.0, false),
            (PointerKind::Mouse, 3.0, true),
        ] {
            pointer.moved_to(kind, (x, 1.0));
            assert_eq!(pointer.hovers(), hovers, "{kind:?} at {x}");
        }
    }
}
