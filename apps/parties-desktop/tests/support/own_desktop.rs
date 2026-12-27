//! What a program needs that tests windows on Windows: a desktop nobody
//! sees, and the harness's words for its one test.

#![expect(unsafe_code, reason = "a desktop of its own is asked of the system")]

use core::ptr;
use std::process::ExitCode;

use windows_sys::Win32::Foundation::{GENERIC_ALL, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HCBT_ACTIVATE, SetWindowsHookExW, WH_CBT,
};

use crate::asked::Asked;

/// Refuses every activation of a window of the hooked thread.
unsafe extern "system" fn never_activate(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 {
        return 1;
    }
    // SAFETY: the values are passed on as the system gave them.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Puts the calling thread, which has no window yet, on a desktop of
/// its own that is not on the screen. Returns the name of that desktop.
pub fn leave_the_users_desktop() -> String {
    let desktop = format!("parties-test-{}", std::process::id());
    let name: Vec<u16> = desktop.encode_utf16().chain([0]).collect();
    // SAFETY: the name is zero-terminated and lives through the call, and
    // the rest is null or a number, as documented. The desktop is never
    // closed: it goes with the program, whose windows are on it. The hook
    // is a function of this program, on this thread, and stays as long.
    let (moved, hook) = unsafe {
        let desktop = CreateDesktopW(
            name.as_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            GENERIC_ALL,
            ptr::null(),
        );
        (
            !desktop.is_null() && SetThreadDesktop(desktop) != 0,
            SetWindowsHookExW(
                WH_CBT,
                Some(never_activate),
                ptr::null_mut(),
                GetCurrentThreadId(),
            ),
        )
    };
    let error = std::io::Error::last_os_error();
    assert!(moved && !hook.is_null(), "no desktop of its own: {error}");
    desktop
}

/// The `main` of a program with the one test `name`: does what its arguments
/// ask for, and says it in the harness's words.
pub fn run_one(name: &str, holds: impl FnOnce() -> bool) -> ExitCode {
    let asked = Asked::of(std::env::args().skip(1));
    let wanted = asked.wants(name);
    if asked.list {
        if wanted {
            println!("{name}: test");
        }
        println!("\n{} tests, 0 benchmarks", u8::from(wanted));
        return ExitCode::SUCCESS;
    }
    if !wanted {
        println!("test result: ok. 0 passed; 0 failed; 0 ignored; 1 filtered out");
        return ExitCode::SUCCESS;
    }
    let held = holds();
    println!("test {name} ... {}", if held { "ok" } else { "FAILED" });
    if held {
        println!("test result: ok. 1 passed; 0 failed; 0 ignored; 0 filtered out");
        ExitCode::SUCCESS
    } else {
        println!("test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 filtered out");
        ExitCode::FAILURE
    }
}
