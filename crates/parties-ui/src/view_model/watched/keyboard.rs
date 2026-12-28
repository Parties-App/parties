//! What the streams do with the keyboard by themselves: from whom they take it
//! ([`ShellModel::may_lead_the_keyboard`]).

use std::sync::atomic::{AtomicBool, Ordering};

use lurq::core::{ElementRef, Signal};

use crate::{
    model::StreamName,
    view_model::{ShellModel, set_if_changed},
};

/// The part of the stage the keyboard goes on to from one that has no place for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PassedTo {
    /// The strip lost the tile it was on, and has none of a stream that is watched.
    Canvas,
    /// The stream has the canvas for itself, without room for a bar: its tile.
    Strip(StreamName),
}

/// Where the keyboard is, as far as the streams have to know.
pub(super) struct Keyboard {
    /// The whole window, with the dialogs and the menus of its own in it.
    window: ElementRef,
    /// The stage of the room: the canvas and the strip, or the tiles.
    stage: ElementRef,
    /// It was on the canvas when a stream took the whole screen.
    under_the_screen: AtomicBool,
    /// Read by what draws the canvas and the strip, which take what is theirs.
    passed: Signal<Option<PassedTo>>,
}

impl Keyboard {
    pub(super) fn new() -> Self {
        Self {
            window: ElementRef::new(),
            stage: ElementRef::new(),
            under_the_screen: AtomicBool::new(false),
            passed: Signal::new(None),
        }
    }
}

fn is_in(place: &ElementRef) -> bool {
    place.focus_visible_within_signal().get_untracked()
}

impl ShellModel {
    /// Whether the keyboard may be led to a stream, its controls or its tile by
    /// something that is no key pressed there: a picture or a control that went,
    /// the end of the whole screen, the answer to a press.
    ///
    /// It is taken from nobody. While a dialog, a menu or the whole screen lies
    /// over the place, it is led nowhere, and what has it outside the stage, a
    /// text field above all, keeps it. This is asked when the keyboard is about
    /// to be moved, and what may not be led then is forgotten: nothing waits
    /// for a dialog to close.
    pub(crate) fn may_lead_the_keyboard(&self) -> bool {
        let Keyboard { window, stage, .. } = &self.inner.watched.keyboard;
        if is_in(window) && !is_in(stage) {
            return false;
        }
        self.snapshot().over_place().is_none()
    }

    /// The keyboard goes on to another part of the stage, which leads it to
    /// what is there: what fades there still is not. The canvas and the strip are
    /// drawn together, and the other takes it in the same pass.
    pub(crate) fn passes_the_keyboard(&self, to: PassedTo) {
        self.inner.watched.keyboard.passed.set(Some(to));
    }

    /// A canvas comes, and the strip with it. What was passed on before is of
    /// others that went, may be minutes ago, and leads nowhere.
    pub(crate) fn forget_the_passed_keyboard(&self) {
        set_if_changed(&self.inner.watched.keyboard.passed, None);
    }

    /// Whether the keyboard was passed to the canvas, which is being drawn. It is
    /// said once.
    pub(crate) fn keyboard_is_for_the_canvas(&self) -> bool {
        let passed = &self.inner.watched.keyboard.passed;
        let is = passed.get() == Some(PassedTo::Canvas);
        if is {
            passed.set(None);
        }
        is
    }

    /// The stream to whose tile in the strip, which is being drawn, the keyboard
    /// was passed. It is said once.
    pub(crate) fn keyboard_is_for_the_strip(&self) -> Option<StreamName> {
        let passed = &self.inner.watched.keyboard.passed;
        let Some(PassedTo::Strip(stream)) = passed.get() else {
            return None;
        };
        passed.set(None);
        Some(stream)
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

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;
