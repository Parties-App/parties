//! What the streams do with the keyboard by themselves: from whom they take it
//! ([`ShellModel::may_lead_the_keyboard`]).

use std::sync::atomic::{AtomicBool, Ordering};

use lurq::core::ElementRef;

use crate::{model::Layer, view_model::ShellModel};

/// Where the keyboard is, as far as the streams have to know.
#[derive(Default)]
pub(super) struct Keyboard {
    /// The whole window, with the dialogs and the menus of its own in it.
    window: ElementRef,
    /// The stage of the room: the canvas and the strip, or the tiles.
    stage: ElementRef,
    /// It was on the canvas when a stream took the whole screen.
    under_the_screen: AtomicBool,
}

fn is_in(place: &ElementRef) -> bool {
    place.focus_visible_within_signal().get_untracked()
}

impl ShellModel {
    /// Whether the keyboard may be led to a stream, its controls or its tile by
    /// something that is no key pressed there: a picture or a control that went,
    /// the end of the whole screen, the answer to a press.
    ///
    /// It is taken from nobody. While something but the whole screen lies over
    /// the place, a dialog or a menu, it is led nowhere, and what has it outside
    /// the stage, a text field above all, keeps it. This is asked when the
    /// keyboard is about to be moved, and what may not be led then is forgotten:
    /// nothing waits for a dialog to close.
    pub(crate) fn may_lead_the_keyboard(&self) -> bool {
        let Keyboard { window, stage, .. } = &self.inner.watched.keyboard;
        if is_in(window) && !is_in(stage) {
            return false;
        }
        let covers = |layer: Layer| layer.covers_place() && layer != Layer::Fullscreen;
        !self.snapshot().layers().into_iter().any(covers)
    }

    /// The place of the whole window, for the element that draws it.
    pub(crate) fn window_area(&self) -> ElementRef {
        self.inner.watched.keyboard.window.clone()
    }

    /// The place of the stage of the room, for the element that draws it.
    pub(crate) fn stage_area(&self) -> ElementRef {
        self.inner.watched.keyboard.stage.clone()
    }

    /// The canvas, which a stream on the whole screen covers, had the keyboard
    /// before that, or `is` not the place it goes back to any more.
    pub(crate) fn keyboard_is_under_the_screen(&self, is: bool) {
        let place = &self.inner.watched.keyboard.under_the_screen;
        place.store(is, Ordering::Relaxed);
    }

    /// The canvas went with the whole screen: whether the keyboard, which it
    /// had, goes to what has its place. A press of the mouse let it go.
    pub(crate) fn goes_on_from_under_the_screen(&self) -> bool {
        let place = &self.inner.watched.keyboard.under_the_screen;
        place.swap(false, Ordering::Relaxed) && self.pressed_by_key()
    }
}
