//! What the shell does with the icon in the tray: it hides the window while
//! there is one, and brings the window back when there is none any more.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use parties_ui::Command;
use parties_ui::model::AppSwitch;

use super::Shell;
use crate::policy::{self, Close};
use crate::services::{TrayEvent, WindowControl};

/// Whether there is an icon, and what its loss did to the window.
#[derive(Debug, Default)]
pub(super) struct TrayState {
    /// Whether there is an icon that brings a hidden window back.
    there: AtomicBool,
    /// The window starts hidden though there is no icon yet: one may come
    /// within a moment ([`Shell::await_tray`]).
    awaited: AtomicBool,
    /// The window is on the screen only because there is no icon: it would
    /// be hidden otherwise, and its user has not come to it since.
    brought_back: AtomicBool,
}

impl TrayState {
    /// The icon went away.
    fn gone(&self, window: &dyn WindowControl) {
        self.there.store(false, Ordering::Release);
        self.waited(window);
    }

    /// Nobody waits for the icon any more.
    fn waited(&self, window: &dyn WindowControl) {
        self.awaited.store(false, Ordering::Release);
        self.leave_nothing_hidden(window);
    }

    /// Whether the window may be hidden: something leads to it, or soon
    /// will.
    fn may_hide(&self) -> bool {
        self.there.load(Ordering::Acquire) || self.awaited.load(Ordering::Acquire)
    }

    /// A window that is hidden without an icon comes back, without the
    /// focus. Asked again as the window opens: the icon may have gone after
    /// it was decided that the window starts hidden.
    pub(super) fn leave_nothing_hidden(&self, window: &dyn WindowControl) {
        if !self.may_hide() && window.is_hidden() {
            self.brought_back.store(true, Ordering::Release);
            window.show(false);
        }
    }

    /// The icon is there. A window that only its absence had brought back
    /// goes where it was: GNOME takes the icons away whenever the screen is
    /// locked, and nobody is to find the window open after each time.
    fn returned(&self, window: &dyn WindowControl) {
        self.there.store(true, Ordering::Release);
        self.awaited.store(false, Ordering::Release);
        if self.brought_back.swap(false, Ordering::AcqRel) && !window.is_in_front() {
            window.hide();
        }
    }

    /// The user works in the window: it stays from now on.
    pub(super) fn user_came(&self) {
        self.brought_back.store(false, Ordering::Release);
    }
}

impl Shell {
    /// Says whether there is a tray icon. Without one a close quits.
    pub fn set_tray_available(&self, available: bool) {
        self.inner.tray.there.store(available, Ordering::Release);
    }

    /// Whether the window starts hidden in the tray
    /// ([`policy::starts_hidden`]). Asked once the tray is known.
    #[must_use]
    pub fn starts_hidden(&self) -> bool {
        policy::starts_hidden(
            self.model().app().is_on(AppSwitch::StartMinimised),
            self.inner.tray.may_hide(),
            self.inner.start,
        )
    }

    /// Has a window that starts hidden stay so for `patience` without an
    /// icon. At sign-in the system starts the client and the panel side by
    /// side, and the window is not to come up in front each time the client
    /// is the faster one. A second start or a link shows it meanwhile. Then
    /// it comes without the focus, and goes once there is an icon.
    pub fn await_tray(&self, patience: Duration) {
        self.inner.tray.awaited.store(true, Ordering::Release);
        let inner = Arc::downgrade(&self.inner);
        self.inner.runtime.spawn(async move {
            tokio::time::sleep(patience).await;
            let Some(inner) = inner.upgrade() else {
                return;
            };
            let ui = Arc::clone(&inner);
            inner.ui.post(move || ui.tray.waited(&*ui.window));
        });
    }

    /// The user closed the window. On the window's thread. `true` ends the
    /// client; `false` keeps it: the window was hidden in the tray.
    #[must_use]
    pub fn close_requested(&self) -> bool {
        let close_to_tray = self.model().app().is_on(AppSwitch::CloseToTray);
        match policy::on_close(close_to_tray, self.inner.tray.there.load(Ordering::Acquire)) {
            Close::ToTray => {
                self.inner.window.hide();
                false
            }
            Close::Quit => true,
        }
    }

    /// What the tray reports. On the window's thread.
    pub fn tray_event(&self, event: TrayEvent) {
        match event {
            TrayEvent::Open => self.inner.window.show(true),
            TrayEvent::ToggleMute => self.model().dispatch(Command::ToggleMute),
            TrayEvent::ToggleDeafen => self.model().dispatch(Command::ToggleDeafen),
            TrayEvent::Quit => self.inner.quit(),
            TrayEvent::Gone => self.inner.tray.gone(&*self.inner.window),
            TrayEvent::There => self.inner.tray.returned(&*self.inner.window),
        }
    }

    /// [`Shell::tray_event`] from any thread. While there is no window yet
    /// it is done before this returns. The end of the client never waits for
    /// that thread, which may be busy or have too many jobs already.
    pub fn post_tray_event(&self, event: TrayEvent) {
        if event == TrayEvent::Quit {
            return self.inner.quit();
        }
        let shell = self.clone();
        self.inner.ui.post(move || shell.tray_event(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::FakeWindow;

    #[test]
    fn a_hidden_window_comes_back_with_the_loss_of_the_icon_and_goes_with_its_return() {
        let (tray, window) = (TrayState::default(), FakeWindow::default());
        tray.returned(&window);
        assert!(window.visible(), "it was never hidden");

        window.hide();
        tray.leave_nothing_hidden(&window);
        assert!(!window.visible(), "the icon leads to it");
        tray.gone(&window);
        assert!(!tray.there.load(Ordering::Acquire));
        assert!(window.visible(), "nothing else leads to it");
        assert_eq!(window.shown(), 0, "the focus stays where it is");
        tray.returned(&window);
        assert!(tray.there.load(Ordering::Acquire));
        assert!(!window.visible(), "as before");
    }

    #[test]
    fn a_window_that_starts_hidden_waits_for_the_icon() {
        // The icon comes in time.
        let (tray, window) = (TrayState::default(), FakeWindow::default());
        window.set_in_front(false);
        tray.awaited.store(true, Ordering::Release);
        window.hide();
        tray.leave_nothing_hidden(&window);
        assert!(!window.visible(), "as the window opens");
        tray.returned(&window);
        tray.waited(&window);
        assert!(!window.visible(), "the icon leads to it");
        tray.gone(&window);
        assert!(window.visible());

        // It comes later: the window does not wait for ever, and goes then.
        let (tray, window) = (TrayState::default(), FakeWindow::default());
        window.set_in_front(false);
        tray.awaited.store(true, Ordering::Release);
        window.hide();
        tray.waited(&window);
        assert!(window.visible());
        assert_eq!(window.shown(), 0, "the focus stays where it is");
        tray.returned(&window);
        assert!(!window.visible());
    }

    #[test]
    fn a_window_that_was_opened_while_it_waited_stays() {
        let (tray, window) = (TrayState::default(), FakeWindow::default());
        tray.awaited.store(true, Ordering::Release);
        window.hide();
        window.show(true);
        window.set_in_front(false);
        tray.waited(&window);
        tray.returned(&window);
        assert!(window.visible());
    }

    #[test]
    fn a_window_its_user_came_to_stays_when_the_icon_returns() {
        // They are in it, or were since.
        for still_in_it in [true, false] {
            let (tray, window) = (TrayState::default(), FakeWindow::default());
            window.hide();
            tray.gone(&window);
            window.set_in_front(still_in_it);
            if !still_in_it {
                tray.user_came();
            }
            tray.returned(&window);
            assert!(window.visible(), "{still_in_it}");
        }
    }

    #[test]
    fn a_window_on_the_screen_does_not_mind_the_icon() {
        let (tray, window) = (TrayState::default(), FakeWindow::default());
        window.set_in_front(false);
        tray.gone(&window);
        tray.returned(&window);
        assert!(window.visible());
    }
}
