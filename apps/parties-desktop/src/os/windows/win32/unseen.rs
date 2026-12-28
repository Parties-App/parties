//! A window for the tests of this module that nobody sees.

use core::ptr;

use parties_ui::window::NativeWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WS_POPUP,
};

/// A window that is never on the screen: a message-only one of the
/// system's own "STATIC" class, without a frame. It has a window
/// procedure and takes messages, and that is all; it is on no desktop.
pub(super) struct Unseen(pub(super) HWND);

impl Unseen {
    pub(super) fn new() -> Self {
        let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
        // SAFETY: the class name is a NUL-terminated UTF-16 string
        // that outlives the call and names a class the system
        // registers for every process; `HWND_MESSAGE` as the parent
        // makes a message-only window, which is never shown; the
        // other pointers are null, which each parameter allows.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!window.is_null(), "a message-only window");
        Self(window)
    }

    pub(super) fn handle(&self) -> NativeWindow {
        self.0 as NativeWindow
    }
}

impl Drop for Unseen {
    fn drop(&mut self) {
        // SAFETY: the handle is this test's own window, made on this
        // thread and destroyed once.
        unsafe { DestroyWindow(self.0) };
    }
}
