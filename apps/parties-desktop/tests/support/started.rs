//! The client itself, started on a desktop nobody sees, with a data
//! directory of its own and nothing of the machine: no device, no key store
//! or entry of the system, no global shortcut, no notification, no tray.

#![expect(
    unsafe_code,
    reason = "a program on another desktop is started, and its window found, through the system"
)]

use core::ptr;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use tempfile::TempDir;
use windows_sys::Win32::Foundation::{HWND, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION,
    STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, IsWindowVisible,
};
use windows_sys::core::w;

const ARGUMENTS: &str = "--keystore file --audio none --video none --no-hotkeys \
    --no-notifications --no-autostart-change --no-tray --no-activate";

/// `parties.exe`, started by a test. It does not outlive this, and nor does
/// its data.
pub struct Client {
    /// That of the process.
    pub id: u32,
    process: OwnedHandle,
    _thread: OwnedHandle,
    _data: TempDir,
}

impl Client {
    /// Starts it on the desktop `name`.
    pub fn start_on(name: &str) -> Self {
        let data = tempfile::tempdir().expect("a directory");
        let program = env!("CARGO_BIN_EXE_parties");
        let line = format!(
            "\"{program}\" --data-dir \"{}\" {ARGUMENTS}",
            data.path().display()
        );
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut desktop: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: desktop.as_mut_ptr(),
            ..STARTUPINFOW::default()
        };
        let mut started = PROCESS_INFORMATION::default();
        // SAFETY: both texts end in a zero and live through the call, which
        // may write into the first; the structures are the ones it takes,
        // and null is allowed for the rest. A debug build is a program of
        // the console, which gets none: its window could come up elsewhere.
        // The two handles it gives are new and the caller's to close.
        unsafe {
            let made = CreateProcessW(
                ptr::null(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                CREATE_NO_WINDOW,
                ptr::null(),
                ptr::null(),
                &raw const startup,
                &raw mut started,
            );
            assert!(made != 0, "{}", std::io::Error::last_os_error());
            Self {
                id: started.dwProcessId,
                process: OwnedHandle::from_raw_handle(started.hProcess),
                _thread: OwnedHandle::from_raw_handle(started.hThread),
                _data: data,
            }
        }
    }

    /// Its main window once it shows, for a thread on the same desktop.
    pub fn window(&self) -> Option<HWND> {
        let mut owner = 0;
        // SAFETY: the title is a constant that ends in a zero, `owner` a
        // place for one number, and a handle that is no window any more, or
        // null, is answered with "no".
        unsafe {
            let window = FindWindowW(ptr::null(), w!("Parties"));
            GetWindowThreadProcessId(window, &raw mut owner);
            (owner == self.id && IsWindowVisible(window) != 0).then_some(window)
        }
    }

    /// What it ended with, if it ended by itself.
    pub fn exit_code(&self) -> Option<u32> {
        let mut code = 0;
        // SAFETY: the handle is open, and `code` is a place for one number.
        unsafe {
            (WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_OBJECT_0
                && GetExitCodeProcess(self.process.as_raw_handle(), &raw mut code) != 0)
                .then_some(code)
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the handle is open. The process ends at once, and its data
        // can be removed only after it.
        unsafe {
            TerminateProcess(self.process.as_raw_handle(), 1);
            WaitForSingleObject(self.process.as_raw_handle(), INFINITE);
        }
    }
}
