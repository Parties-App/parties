//! The state of a key, whichever program has the focus.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Whether the key or mouse button with this virtual-key code is down
/// right now, whichever program has the focus.
#[must_use]
pub fn key_down(virtual_key: u16) -> bool {
    // SAFETY: `GetAsyncKeyState` takes a number and returns a number; it
    // has no precondition, and a code that names no key reads as "up".
    let state = unsafe { GetAsyncKeyState(i32::from(virtual_key)) };
    // The most significant bit says "down".
    state < 0
}
