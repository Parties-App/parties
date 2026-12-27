//! What a tap opened: a tile of the strip or a picture on the canvas. A finger
//! points at nothing, so its first tap brings the buttons and the next one
//! presses. One stands open at most.

use std::sync::Mutex;

use lurq::{
    app::events::{MouseEvent, PointerKind},
    core::{ElementRef, Signal},
};

use super::lock;
use crate::{
    model::StreamName,
    view_model::{ShellModel, set_if_changed},
};

/// What of a stream shows its buttons for a tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    /// Its tile in the strip.
    Tile(StreamName),
    /// Its picture on the canvas.
    Picture(StreamName),
}

pub(super) struct ByTap {
    what: Signal<Option<Opened>>,
    /// Where it is.
    place: Mutex<ElementRef>,
}

impl ByTap {
    pub(super) fn new() -> Self {
        Self {
            what: Signal::new(None),
            place: Mutex::default(),
        }
    }
}

impl ShellModel {
    /// What a tap opened, for as long as it is open.
    pub(crate) fn opened(&self) -> Option<Opened> {
        self.inner.watched.by_tap.what.get()
    }

    /// Whether `event`, a press on something that has the pointer on it where
    /// `hovered`, opens that: it is of a finger, or of a pen that shows nothing
    /// there.
    pub(crate) fn tap_opens(&self, event: &MouseEvent, hovered: bool) -> bool {
        let has_buttons = hovered && !self.inner.watched.pointer.waits(false);
        let by_finger = event.pointer_kind != PointerKind::Mouse;
        by_finger && !has_buttons && !self.follows_a_press(event)
    }

    /// Opens `what`, which is at `place`, and closes what was open.
    pub(crate) fn open(&self, what: Opened, place: &ElementRef) {
        let open = &self.inner.watched.by_tap;
        lock(&open.place).clone_from(place);
        set_if_changed(&open.what, Some(what));
    }

    /// Closes what is open, where `goes` says so of it.
    pub(crate) fn close_opened(&self, goes: impl FnOnce(Opened) -> bool) {
        let open = &self.inner.watched.by_tap.what;
        if open.get_untracked().is_some_and(goes) {
            open.set(None);
        }
    }

    /// A press anywhere in the window: one beside what is open closes it.
    pub(crate) fn pressed_beside_opened(&self, event: &MouseEvent) {
        let place = lock(&self.inner.watched.by_tap.place).clone();
        self.close_opened(|_| !super::pointer::lies_on(&place, (event.x, event.y)));
    }
}
