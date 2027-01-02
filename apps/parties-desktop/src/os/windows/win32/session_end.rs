//! The end of the session: the user logs off, the computer is shut down or
//! restarted, or an installer has the Restart Manager close the client.
//!
//! Windows says so to windows: `WM_QUERYENDSESSION` asks whether the session
//! may end, and `WM_ENDSESSION` says whether it does. The client has a window
//! for that alone, never shown, on a thread of its own, as Microsoft advises
//! a program that has none to show (documentation of `SetConsoleCtrlHandler`).
//! So it does not matter how the other windows are, or how many, and their
//! thread is free to close them while the system waits for the answer of this
//! one: the session goes on ending once all programs have returned from
//! `WM_ENDSESSION` (its documentation).
//!
//! - The question is answered with "yes", as every window does by itself, and
//!   nothing is done for it: another program may still say "no".
//! - "It does not end" is such a "no", and nothing is done for that either.
//! - "It ends" is the end of the client, whatever the reason:
//!   `ENDSESSION_CLOSEAPP` of the Restart Manager wants the same.
//! - A program that asks all windows of this one to close means those somebody
//!   sees. This one stays, or the end of the session would not be heard later.

use core::ptr;
use std::cell::OnceCell;
use std::io;
use std::sync::mpsc::{SyncSender, sync_channel};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassExW, WM_CLOSE,
    WM_ENDSESSION, WNDCLASSEXW, WS_POPUP,
};

/// The class of the window, by which a test finds it.
pub const CLASS: &str = "PartiesSessionEnd";

/// Called when the session ends. Windows may end the process once this has
/// returned.
pub type Ends = Box<dyn Fn() + Send>;

thread_local! {
    /// What the window of this thread does when the session ends.
    static ENDS: OnceCell<Ends> = const { OnceCell::new() };
}

/// Calls `ends` when the session ends, on a thread of its own, for as long as
/// the process lives. Returns when the window is there.
///
/// # Errors
///
/// What the system says of the thread or the window.
pub fn watch(ends: Ends) -> io::Result<()> {
    let (tells, told) = sync_channel(1);
    std::thread::Builder::new()
        .name("parties-session".to_owned())
        .spawn(move || listen(ends, &tells))?;
    // The thread says something before it ends.
    told.recv().map_err(io::Error::other)?
}

/// Makes the window and hands it its messages.
fn listen(ends: Ends, tells: &SyncSender<io::Result<()>>) {
    ENDS.with(|cell| drop(cell.set(ends)));
    let made = make_window();
    let is_made = made.is_ok();
    let _ = tells.send(made);
    if is_made {
        answer_messages();
    }
}

fn make_window() -> io::Result<()> {
    let name: Vec<u16> = CLASS.encode_utf16().chain([0]).collect();
    // SAFETY: null names the program itself, which stays loaded. The structure
    // says its size, its text ends in a zero and lives through both calls, and
    // its procedure is a function of this module. The window is one of the top
    // level, for those alone are told, and has no style that shows it. It
    // belongs to this thread and stays as long.
    let window = unsafe {
        let program = GetModuleHandleW(ptr::null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(hear),
            hInstance: program,
            lpszClassName: name.as_ptr(),
            ..WNDCLASSEXW::default()
        };
        // It fails for a class that is there already, which will do.
        RegisterClassExW(&raw const class);
        CreateWindowExW(
            0,
            name.as_ptr(),
            ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            program,
            ptr::null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Waits for the messages of this thread, for ever: nobody closes the window.
fn answer_messages() {
    let mut message = Default::default();
    // SAFETY: `message` is a place for one message, which the first call
    // fills and the second reads. Null stands for all windows of this thread.
    // The first answers 0 for a wish to end and -1 for an error.
    unsafe {
        while GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&raw const message);
        }
    }
}

/// The procedure of the window. What it does not know is answered as the
/// system does by itself, and so is the question whether the session may end.
unsafe extern "system" fn hear(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_ENDSESSION {
        if wparam != 0 {
            tracing::info!(
                reasons = format!("{lparam:#x}"),
                "the system ends the client"
            );
            ENDS.with(|ends| {
                if let Some(ends) = ends.get() {
                    ends();
                }
            });
        }
        return 0;
    }
    if message == WM_CLOSE {
        return 0;
    }
    // SAFETY: the values are passed on as the system gave them.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
