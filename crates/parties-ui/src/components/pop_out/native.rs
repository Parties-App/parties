//! The window of a popped-out stream as the system knows it, for what only the
//! platform shell can do with it.

use std::sync::Arc;

use lurq::{app::window::WindowHandle, raw_window_handle::RawWindowHandle};

use crate::model::Proportions;

/// A window as the system knows it: on Windows its `HWND`, as the number it
/// is; under X11 the number the server gave it; on macOS the address of the
/// `NSView` it draws into, to find the window by and not to be followed.
pub type NativeWindow = isize;

/// The system's handle of `window`; `None` before the system has made the
/// window, once it is closed, and on a system whose windows have no such
/// number.
pub(crate) fn native(window: &WindowHandle) -> Option<NativeWindow> {
    number_of(window.raw_window_handle()?)
}

fn number_of(handle: RawWindowHandle) -> Option<NativeWindow> {
    match handle {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        RawWindowHandle::Xlib(handle) => NativeWindow::try_from(handle.window).ok(),
        RawWindowHandle::AppKit(handle) => Some(handle.ns_view.as_ptr() as NativeWindow),
        _ => None,
    }
}

/// Keeps the window in `Proportions` while one of its edges is dragged, as
/// only the platform can. Called on the window's thread as the window draws
/// its first frame, and again when the proportions of the picture change.
/// The window is `None` until the system has made it: `false` then, and it
/// is called again in the next frame. Several windows are held at once, each in
/// its own; one is let go as the system takes it down.
pub type HoldShape = Arc<dyn Fn(Option<NativeWindow>, Proportions) -> bool + Send + Sync>;

#[cfg(test)]
mod tests {
    use core::num::NonZeroIsize;
    use core::ptr::NonNull;

    use lurq::raw_window_handle::{
        AppKitWindowHandle, RawWindowHandle, WaylandWindowHandle, Win32WindowHandle,
        XlibWindowHandle,
    };

    use super::number_of;

    #[test]
    fn a_window_has_the_number_its_system_knows_it_by() {
        let window = NonZeroIsize::new(0x1234).expect("not zero");
        let windows = RawWindowHandle::Win32(Win32WindowHandle::new(window));
        assert_eq!(number_of(windows), Some(0x1234));
        // macOS: the view the window draws into.
        let view = NonNull::from(&windows);
        let macos = RawWindowHandle::AppKit(AppKitWindowHandle::new(view.cast()));
        assert_eq!(number_of(macos), Some(view.as_ptr() as isize));
        let x11 = RawWindowHandle::Xlib(XlibWindowHandle::new(7));
        assert_eq!(number_of(x11), Some(7));
        // A window there has no number.
        let wayland = RawWindowHandle::Wayland(WaylandWindowHandle::new(view.cast()));
        assert_eq!(number_of(wayland), None);
    }
}
