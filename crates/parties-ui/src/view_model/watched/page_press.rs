//! The second half of a press after which the page of an activity is under the
//! pointer.
//!
//! What is pressed in the client may take away what lies over a page, or make the
//! page larger: "Stop watching", the way out of the whole screen, the last button of a
//! dialog. The second half of a double click there lands on whatever the plugin has at
//! that place, and the plugin would hear of a press nobody meant for it: in a game one
//! that cannot be taken back. So for as long as such a half may come
//! ([`SECOND_PRESS`]) the place of the last press of the client takes none on a page
//! ([`ShellModel::pressed_before_page`]).
//!
//! That is any press but one on the page itself, whatever it did: where no page comes
//! under it, nothing is there to be kept from it. What changes by itself is no press,
//! and a pointer that went elsewhere means what it presses next.

use std::sync::Mutex;

use lurq::{
    app::{
        ctx::{Ctx, Timeout},
        events::{MouseButton, MouseEvent},
        window::WindowHandle,
    },
    core::Signal,
};

use super::{
    lock,
    presses::{InWindow, Place, SECOND_PRESS},
};
use crate::view_model::{ShellModel, set_if_changed};

/// A press of the client whose second half may come.
#[derive(Clone, Copy, PartialEq)]
struct Pressed {
    at: Place,
    /// The page left the whole screen since.
    left_screen: bool,
}

pub(super) struct PagePress {
    /// The last one, as long as it may.
    place: Signal<Option<Pressed>>,
    /// Where a page is pressed, until the root of the window hears of that press too.
    on_page: Mutex<Option<(f32, f32)>>,
    /// Forgets the place.
    ends: Mutex<Option<Timeout>>,
}

impl PagePress {
    pub(super) fn new() -> Self {
        Self {
            place: Signal::new(None),
            on_page: Mutex::default(),
            ends: Mutex::default(),
        }
    }
}

impl ShellModel {
    /// A press went down on what a plugin draws, and the next one there is meant for
    /// it as well.
    pub(crate) fn pressed_on_page(&self, event: &MouseEvent) {
        let press = &self.inner.watched.page_press;
        *lock(&press.on_page) = Some((event.x, event.y));
        set_if_changed(&press.place, None);
    }

    /// The client is pressed, or the page is ([`Self::pressed_on_page`]).
    pub(in crate::view_model) fn note_press_before_page(&self, event: &MouseEvent) {
        let press = &self.inner.watched.page_press;
        let is_on_page = lock(&press.on_page).take() == Some((event.x, event.y));
        if is_on_page || event.from_keyboard || event.button != MouseButton::Left {
            return;
        }
        let standing = self.inner.watched.presses.standing(InWindow::Main);
        press.place.set(Some(Pressed {
            at: Place::of(event, standing),
            left_screen: false,
        }));
        if let Some(ends) = &*lock(&press.ends) {
            ends.restart();
        }
    }

    /// The pointer is where `event` says.
    pub(super) fn pointer_leaves_page_press(&self, event: &MouseEvent) {
        let watched = &self.inner.watched;
        let now = Place::of(event, watched.presses.standing(InWindow::Main));
        let place = &watched.page_press.place;
        let pressed = place.get_untracked();
        if pressed.is_some_and(|pressed| pressed.at.is_left_on_screen_by(now)) {
            place.set(None);
        }
    }

    /// Where in the main window a page takes no press now. The window may have moved
    /// since: who leaves the whole screen has it smaller and elsewhere, under a pointer
    /// that rests. Whoever draws what takes that press reads it, and is drawn again
    /// with every move of that `window` only where there is such a place.
    pub(crate) fn pressed_before_page(
        &self,
        window: impl FnOnce() -> WindowHandle,
    ) -> Option<(f32, f32)> {
        let watched = &self.inner.watched;
        let pressed = watched.page_press.place.get()?;
        self.window_stands(InWindow::Main, &window());
        Some(self.in_main(pressed))
    }

    /// The page that had the whole screen gives it back, or is gone.
    pub(crate) fn page_leaves_the_screen(&self) {
        let place = &self.inner.watched.page_press.place;
        if let Some(pressed) = place.get_untracked() {
            place.set(Some(Pressed {
                left_screen: true,
                ..pressed
            }));
        }
    }

    /// Where in the main window nothing takes a press now, for the page left the whole
    /// screen by one there. Its bar was at the edge of the monitor, and so are the
    /// buttons of a window that fills it: twice on "Close" would close both. Whoever
    /// reads it said before where the window is.
    pub(crate) fn pressed_on_whole_screen(&self) -> Option<(f32, f32)> {
        let pressed = self.inner.watched.page_press.place.get()?;
        pressed.left_screen.then(|| self.in_main(pressed))
    }

    fn in_main(&self, pressed: Pressed) -> (f32, f32) {
        let presses = &self.inner.watched.presses;
        pressed.at.on_screen_from(presses.standing(InWindow::Main))
    }

    /// Gives it the clock of the main window.
    pub(super) fn time_page_press(&self, ctx: &mut Ctx) {
        let press = &self.inner.watched.page_press;
        let place = press.place.clone();
        let ends = ctx.create_timeout(SECOND_PRESS, move || set_if_changed(&place, None));
        *lock(&press.ends) = Some(ends);
    }
}
