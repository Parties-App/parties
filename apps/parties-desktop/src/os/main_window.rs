//! The main window on a real system.

#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};

#[cfg(any(windows, target_os = "linux"))]
use parties_ui::window::NativeWindow;
use parties_ui::window::{ChangeFullScreen, Host};

#[cfg(target_os = "linux")]
use super::linux;
#[cfg(target_os = "macos")]
use super::macos;
#[cfg(windows)]
use super::windows;
use crate::services::WindowControl;

/// The main window: lurq's, plus what only the system can do to it.
#[derive(Default)]
pub struct SystemWindow {
    /// The window, once its event loop is about to run.
    host: Mutex<Option<Host>>,
    #[cfg(target_os = "linux")]
    front: Arc<linux::front::Front>,
}

impl core::fmt::Debug for SystemWindow {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SystemWindow").finish_non_exhaustive()
    }
}

impl SystemWindow {
    /// The window is about to open.
    pub fn attach(&self, host: Host) {
        *self.host.lock().unwrap_or_else(PoisonError::into_inner) = Some(host);
    }

    /// The system's handle of the window, while it is open.
    #[cfg(any(windows, target_os = "linux"))]
    pub(super) fn native(&self) -> Option<NativeWindow> {
        self.host()?.native()
    }

    /// The window, once it is about to open.
    fn host(&self) -> Option<Host> {
        self.host
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl WindowControl for SystemWindow {
    fn show(&self, activate: bool) {
        let Some(host) = self.host() else { return };
        #[cfg(target_os = "linux")]
        if let Some(window) = self.native().filter(|_| !activate && host.is_hidden()) {
            self.front.leave(window);
        }
        host.show(activate);
        // The toolkit has no command that brings a window to the front:
        // the system is asked once the window is on the screen.
        #[cfg(windows)]
        if activate {
            host.when_drawn(windows::win32::bring_to_front);
        }
        #[cfg(target_os = "linux")]
        if activate {
            let front = Arc::clone(&self.front);
            host.when_drawn(move |window| {
                front.bring(window);
                true
            });
        }
        #[cfg(target_os = "macos")]
        if activate {
            macos::app::bring_to_front();
        }
    }

    fn hide(&self) {
        if let Some(host) = self.host() {
            host.hide();
        }
    }

    fn is_in_front(&self) -> bool {
        #[cfg(windows)]
        {
            self.native().is_some_and(windows::win32::is_in_front)
        }
        #[cfg(not(windows))]
        {
            self.host().is_some_and(|host| {
                #[cfg(target_os = "linux")]
                if let Some(window) = host.native() {
                    return !host.is_hidden() && self.front.is(window);
                }
                host.is_focused()
            })
        }
    }

    fn is_visible(&self) -> bool {
        #[cfg(windows)]
        {
            self.native().is_some_and(windows::win32::is_on_screen)
        }
        #[cfg(not(windows))]
        {
            self.host().is_some_and(|host| host.is_shown())
        }
    }

    fn set_full_screen(&self, full_screen: bool, carried_out: Box<dyn Fn() + Send>) {
        // lurq's borderless full screen on the monitor the window is on;
        // leaving it puts the window back where the system remembers it.
        if let Some(host) = self.host() {
            host.set_full_screen_and(full_screen, move |_| carried_out());
        }
    }

    fn is_hidden(&self) -> bool {
        self.host().is_some_and(|host| host.is_hidden())
    }

    fn own_place(&self, reported: (i32, i32)) -> Option<(i32, i32)> {
        #[cfg(windows)]
        {
            self.native()
                .map_or(Some(reported), windows::win32::full_screen::own_place)
        }
        #[cfg(not(windows))]
        {
            Some(reported)
        }
    }

    fn on_screen(&self, x: i32, y: i32) -> bool {
        #[cfg(windows)]
        {
            windows::win32::monitors::point_on_monitor(x, y)
        }
        #[cfg(target_os = "macos")]
        {
            macos::app::point_on_screen(x, y)
        }
        #[cfg(target_os = "linux")]
        {
            linux::monitors::point_on_monitor(x, y)
        }
    }

    fn quit(&self) {
        if let Some(host) = self.host() {
            host.close();
        }
    }
}

/// When the main window changes its full screen, and what has to be done to
/// it so that it fills its monitor, where the toolkit falls short: on
/// Windows.
#[must_use]
pub fn change_full_screen() -> Option<ChangeFullScreen> {
    #[cfg(windows)]
    {
        Some(Arc::new(|window, ask| {
            if !windows::win32::full_screen::change(window, ask) {
                tracing::warn!("a maximised window may end at the taskbar in full screen");
            }
        }))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_never_opened_takes_every_call() {
        // There is no window to show, hide or close.
        let window = SystemWindow::default();
        window.show(true);
        window.hide();
        window.quit();
        // A window that is not there is not in front and not on the screen.
        assert!(!window.is_in_front());
        assert!(!window.is_visible());
        assert_eq!(window.own_place((3, 4)), Some((3, 4)));
    }
}
