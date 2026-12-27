//! A dialog of the installer has the icon of the program in its title: the
//! executable is started with a command line it refuses, which it says in a
//! dialog before it looks at anything of the machine.
//!
//! **Nothing is seen and nobody is disturbed**: it runs on a desktop of the
//! test's own, which is never the one on the screen. Where the system gives
//! no such desktop the test fails and starts nothing.

#![cfg(windows)]
#![expect(
    unsafe_code,
    reason = "a program on another desktop is started, and its dialog asked, through the system"
)]

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GENERIC_ALL, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetBitmapBits};
use windows::Win32::System::StationsAndDesktops::{
    CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop,
};
use windows::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
    TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetIconInfo, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, ICONINFO,
    IsWindowVisible, PostMessageW, SendMessageW, WM_CLOSE, WM_GETICON,
};
use windows::core::{HSTRING, Owned, PCWSTR, PWSTR, w};

/// How long the dialog gets to come up, and the program to end.
const LIMIT: Duration = Duration::from_secs(30);
const BETWEEN_LOOKS: Duration = Duration::from_millis(20);

/// The installer, started by the test. It does not outlive it.
struct Installer {
    id: u32,
    process: Owned<HANDLE>,
    _thread: Owned<HANDLE>,
}

impl Installer {
    /// Starts it on the desktop `name` with an option it does not know.
    fn start(name: &str) -> Self {
        let line = format!(
            "\"{}\" --no-such-option",
            env!("CARGO_BIN_EXE_parties-setup")
        );
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut desktop: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(desktop.as_mut_ptr()),
            ..STARTUPINFOW::default()
        };
        let mut started = PROCESS_INFORMATION::default();
        // SAFETY: both texts end in a zero and live through the call, which
        // may write into the first; the structures are the ones it takes.
        // The two handles it gives are the caller's to close.
        unsafe {
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS::default(),
                None,
                PCWSTR::null(),
                &raw const startup,
                &raw mut started,
            )
            .expect("started");
            Self {
                id: started.dwProcessId,
                process: Owned::new(started.hProcess),
                _thread: Owned::new(started.hThread),
            }
        }
    }

    /// The code it ends with, within [`LIMIT`].
    fn exit_code(&self) -> u32 {
        let limit = LIMIT.as_millis() as u32;
        let mut code = 0;
        // SAFETY: the handle is open, and `code` a place for one number.
        unsafe {
            assert_eq!(WaitForSingleObject(*self.process, limit), WAIT_OBJECT_0);
            GetExitCodeProcess(*self.process, &raw mut code).expect("it ended");
        }
        code
    }
}

impl Drop for Installer {
    fn drop(&mut self) {
        // SAFETY: the handle is open. One that has ended is left as it is.
        let _ = unsafe { TerminateProcess(*self.process, 1) };
    }
}

/// The dialog of `installer`, once it shows, on the desktop of this thread.
fn dialog_of(installer: &Installer) -> Option<HWND> {
    // SAFETY: the texts are constants that end in a zero, `owner` is a place
    // for one number, and the handle is the one the system just gave.
    unsafe {
        let dialog = FindWindowW(w!("#32770"), w!("Parties")).ok()?;
        let mut owner = 0;
        GetWindowThreadProcessId(dialog, Some(&raw mut owner));
        (owner == installer.id && IsWindowVisible(dialog).as_bool()).then_some(dialog)
    }
}

/// The pixels of the icon `window` answers with: blue, green, red and alpha
/// of each, the top row first.
fn pixels(window: HWND, kind: u32) -> Vec<u8> {
    let mut parts = ICONINFO::default();
    // More than an icon of a title or the taskbar has at any scaling.
    let mut found = vec![0_u8; 256 * 256 * 4];
    // SAFETY: the message is of two numbers. The bitmaps `GetIconInfo` makes
    // are the caller's to delete, and the room for the pixels is as large as
    // the call is told.
    let length = unsafe {
        let icon = SendMessageW(window, WM_GETICON, Some(WPARAM(kind as usize)), None);
        assert_ne!(icon.0, 0, "the dialog has an icon");
        GetIconInfo(HICON(icon.0 as *mut c_void), &raw mut parts).expect("an icon");
        let length = GetBitmapBits(
            parts.hbmColor,
            found.len() as i32,
            found.as_mut_ptr().cast(),
        );
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        length
    };
    found.truncate(usize::try_from(length).expect("a length"));
    found
}

/// The drawing of the `.ico` file with as many pixels as `like`, in the same
/// order; `None` where it has none of that size.
fn drawing(like: &[u8]) -> Option<Vec<u8>> {
    /// The header in front of the pixels of a drawing.
    const HEADER: usize = 40;
    let file = include_bytes!("../res/parties.ico");
    let count = usize::from(file[4]);
    file[6..].chunks_exact(16).take(count).find_map(|entry| {
        let side = usize::from(entry[0]);
        let start = u32::from_le_bytes(entry[12..16].try_into().expect("four")) as usize;
        (side > 0 && side * side * 4 == like.len()).then(|| {
            // The file begins with the bottom row.
            let rows = file[start + HEADER..][..like.len()].chunks_exact(side * 4);
            rows.rev().flatten().copied().collect()
        })
    })
}

#[test]
fn a_dialog_has_the_icon_of_the_program() {
    let name = format!("parties-setup-test-{}", std::process::id());
    // SAFETY: the name ends in a zero and lives through the call; the rest is
    // nothing or a number. This thread has no window yet. The desktop goes
    // with the two programs.
    unsafe {
        let desktop = CreateDesktopW(
            &HSTRING::from(&name),
            PCWSTR::null(),
            None,
            DESKTOP_CONTROL_FLAGS::default(),
            GENERIC_ALL.0,
            None,
        )
        .expect("a desktop of its own");
        SetThreadDesktop(desktop).expect("no window yet");
    }
    let installer = Installer::start(&name);
    let started = Instant::now();
    let dialog = loop {
        if let Some(dialog) = dialog_of(&installer) {
            break dialog;
        }
        assert!(started.elapsed() < LIMIT, "no dialog came up");
        std::thread::sleep(BETWEEN_LOOKS);
    };
    let [small, big] = [ICON_SMALL, ICON_BIG].map(|kind| pixels(dialog, kind));
    // SAFETY: a message of two numbers. Closed like this, a dialog is
    // cancelled.
    unsafe { PostMessageW(Some(dialog), WM_CLOSE, WPARAM(0), LPARAM(0)) }.expect("asked to close");
    assert_eq!(installer.exit_code(), 2, "refused as before");

    assert!(small.len() < big.len(), "each in its size");
    for icon in [small, big] {
        match drawing(&icon) {
            Some(drawing) => assert!(icon == drawing, "another icon of {} bytes", icon.len()),
            None => println!("no drawing of {} bytes to compare", icon.len()),
        }
    }
}
