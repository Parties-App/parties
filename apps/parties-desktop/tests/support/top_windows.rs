//! The windows a process of a test has.

#![expect(unsafe_code, reason = "the system is asked for them")]

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
use windows_sys::core::BOOL;

/// The windows of the top level of this process, seen or not, on the desktop of
/// the calling thread: those the system tells that the session ends.
pub fn windows_of(process: u32) -> Vec<HWND> {
    unsafe extern "system" fn take(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the parameter is the list below, which nobody else uses
        // while the windows are counted.
        unsafe { (*(found as *mut Vec<HWND>)).push(window) };
        1
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the function above is called before this returns, and with this
    // list alone; `owner` is a place for one number.
    unsafe {
        EnumWindows(Some(take), &raw mut found as LPARAM);
        found.retain(|window| {
            let mut owner = 0;
            GetWindowThreadProcessId(*window, &raw mut owner);
            owner == process
        });
    }
    found
}
