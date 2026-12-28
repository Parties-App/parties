//! The window of a driven client.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::Driven;
use crate::services::WindowControl;

/// The main window of a driven client: the system's, which never comes to
/// the front.
pub(super) struct QuietWindow {
    pub(super) window: Arc<dyn WindowControl>,
    pub(super) driven: Arc<Driven>,
}

impl WindowControl for QuietWindow {
    fn show(&self, activate: bool) {
        if activate {
            self.driven
                .activations_asked
                .fetch_add(1, Ordering::Relaxed);
        }
        self.window.show(false);
    }

    fn hide(&self) {
        self.window.hide();
    }

    fn is_in_front(&self) -> bool {
        // The window never has the focus: whether somebody looks at it is
        // what the test says.
        self.driven.attended.load(Ordering::Relaxed) || self.window.is_in_front()
    }

    fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    fn is_hidden(&self) -> bool {
        self.window.is_hidden()
    }

    fn own_place(&self, reported: (i32, i32)) -> Option<(i32, i32)> {
        self.window.own_place(reported)
    }

    fn on_screen(&self, x: i32, y: i32) -> bool {
        self.window.on_screen(x, y)
    }

    fn set_full_screen(&self, full_screen: bool, carried_out: Box<dyn Fn() + Send>) {
        self.window.set_full_screen(full_screen, carried_out);
    }

    fn quit(&self) {
        self.window.quit();
    }
}
