//! The client hears that the session ends, ends by itself, and holds nobody up
//! (`os::windows::win32::session_end`).
//!
//! Nobody logs off here. Windows says it by messages to the windows of a
//! program, and this test sends the same ones, to two programs only: itself,
//! and `parties.exe` that it started. The latter is on a desktop nobody sees
//! (`support/own_desktop.rs`). What a real end of the session does besides, in
//! which order it asks the windows and what it does to who takes too long, is
//! not tried.

#[cfg(not(windows))]
fn main() {
    println!("test result: ok. 0 passed; 0 failed; 1 ignored (on Unix there are signals)");
}

#[cfg(windows)]
#[path = "support/asked.rs"]
mod asked;

#[cfg(windows)]
#[path = "support/own_desktop.rs"]
mod own_desktop;

#[cfg(windows)]
#[path = "support/started.rs"]
mod started;

#[cfg(windows)]
#[path = "support/top_windows.rs"]
mod top_windows;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    on_windows::run()
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "windows are asked and told what Windows would")]
mod on_windows {
    use std::process::ExitCode;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use parties_desktop::os::windows::win32::session_end;
    use parties_desktop::shell::SYSTEM_WAITS;
    use parties_update::desktop::{Asked, ask_to_close, pipe_name};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ENDSESSION_CLOSEAPP, ENDSESSION_CRITICAL, ENDSESSION_LOGOFF, GetClassNameW, IsWindow,
        IsWindowVisible, SMTO_NORMAL, SW_HIDE, SW_SHOWMINNOACTIVE, SendMessageTimeoutW, ShowWindow,
        WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION,
    };

    use crate::own_desktop::{leave_the_users_desktop, run_one};
    use crate::started::Client;
    use crate::top_windows::windows_of;

    const NAME: &str = "the_client_ends_with_the_session_and_not_before";

    /// A shutdown or a restart, a user who logs off, an installer, and a system
    /// that does not wait for anybody.
    const REASONS: [u32; 4] = [
        0,
        ENDSESSION_LOGOFF,
        ENDSESSION_CLOSEAPP,
        ENDSESSION_CRITICAL,
    ];

    /// So long Windows waits for the answer to each message.
    const WINDOWS_WAITS: Duration = Duration::from_secs(5);
    const TO_OPEN: Duration = Duration::from_secs(60);
    const TO_END: Duration = Duration::from_secs(15);
    const BETWEEN_LOOKS: Duration = Duration::from_millis(20);

    /// Sends a message as the system does. `None`: no answer came in time.
    fn says(window: HWND, message: u32, wparam: WPARAM, reasons: u32) -> Option<usize> {
        let mut answer = 0;
        let patience = WINDOWS_WAITS.as_millis() as u32;
        // SAFETY: a message of two numbers to a window of this test; `answer`
        // is a place for one. A window that is gone is an error.
        let came = unsafe {
            SendMessageTimeoutW(
                window,
                message,
                wparam,
                reasons as LPARAM,
                SMTO_NORMAL,
                patience,
                &raw mut answer,
            )
        };
        (came != 0).then_some(answer)
    }

    fn class_of(window: HWND) -> String {
        let mut name = [0_u16; 64];
        // SAFETY: the call writes no more than the room it is told of.
        let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..len as usize])
    }

    /// The window that listens, among these.
    fn listening(windows: &[HWND]) -> Option<HWND> {
        let mut windows = windows.iter().copied();
        windows.find(|window| class_of(*window) == session_end::CLASS)
    }

    fn is_shown(window: HWND) -> bool {
        // SAFETY: the call takes a handle and returns a number.
        unsafe { IsWindowVisible(window) != 0 }
    }

    /// What is done with each word of the system.
    fn only_the_end_is_an_end() {
        let ended = Arc::new(AtomicU32::new(0));
        let counts = Arc::clone(&ended);
        session_end::watch(Box::new(move || {
            // The system goes on when it has its answer, so this comes first.
            std::thread::sleep(Duration::from_millis(100));
            counts.fetch_add(1, Ordering::SeqCst);
        }))
        .expect("a window that listens");
        // Only windows of the top level are told, and these are those alone.
        let window = listening(&windows_of(std::process::id())).expect("one of the top level");
        assert!(!is_shown(window));
        let count = || ended.load(Ordering::SeqCst);
        for reasons in REASONS {
            assert_eq!(says(window, WM_QUERYENDSESSION, 0, reasons), Some(1));
            assert_eq!(says(window, WM_ENDSESSION, 0, reasons), Some(0));
        }
        assert_eq!(count(), 0, "it was asked, and another program said no");
        says(window, WM_CLOSE, 0, 0);
        // SAFETY: the call takes a handle, which may be of no window any more.
        assert!(unsafe { IsWindow(window) } != 0, "it listens on");
        for (before, reasons) in (0..).zip(REASONS) {
            assert_eq!(count(), before);
            assert_eq!(says(window, WM_ENDSESSION, 1, reasons), Some(0));
            assert_eq!(count(), before + 1, "{reasons:#x}");
        }
    }

    /// Waits for it, in a client that runs.
    fn once<T>(client: &Client, what: &str, mut look: impl FnMut() -> Option<T>) -> T {
        let began = Instant::now();
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert_eq!(client.exit_code(), None, "the client ended by itself");
            assert!(began.elapsed() < TO_OPEN, "it never came: {what}");
            std::thread::sleep(BETWEEN_LOOKS);
        }
    }

    /// What the client ends with, which has to be soon.
    fn ends(client: &Client) -> u32 {
        let began = Instant::now();
        loop {
            if let Some(code) = client.exit_code() {
                return code;
            }
            assert!(began.elapsed() < TO_END, "it goes on");
            std::thread::sleep(BETWEEN_LOOKS);
        }
    }

    /// A client that only starts is told to end, as soon as it hears anything:
    /// it ends, and is not one that goes on and has told its engine that it
    /// would not.
    fn the_client_ends_that_only_starts(desktop: &str) {
        let data = tempfile::tempdir().expect("a directory");
        let client = Client::start_on(desktop, data.path());
        let pipe = pipe_name(data.path());
        once(&client, "the answer to an installer", || {
            (ask_to_close(&pipe, TO_OPEN) == Asked::Closing).then_some(())
        });
        let is_open = client.window().is_some();
        // The user starts it again, and is not left with nothing.
        let again = Client::start_on(desktop, data.path());
        assert_eq!(ends(&client), 0);
        println!("asked by an installer, with a window: {is_open}");
        once(&again, "the window of the next start", || again.window());
        drop(again);

        let data = tempfile::tempdir().expect("a directory");
        let client = Client::start_on(desktop, data.path());
        let window = once(&client, "the window that listens", || {
            listening(&windows_of(client.id))
        });
        let is_open = client.window().is_some();
        says(window, WM_ENDSESSION, 1, 0);
        assert_eq!(ends(&client), 0);
        println!("told by the system, with a window: {is_open}");
    }

    /// The client itself: all its windows are told, as Windows tells them, with
    /// the main one left `how` this says.
    fn the_client_ends(desktop: &str, how: Option<i32>, reasons: u32) {
        let data = tempfile::tempdir().expect("a directory");
        let client = Client::start_on(desktop, data.path());
        let main = once(&client, "the main window", || client.window());
        once(&client, "the one that listens", || {
            listening(&windows_of(client.id))
        });
        if let Some(how) = how {
            // SAFETY: the window of a client of this test, on a desktop
            // nobody sees.
            unsafe { ShowWindow(main, how) };
        }
        let windows = windows_of(client.id);
        for window in &windows {
            assert_eq!(says(*window, WM_QUERYENDSESSION, 0, reasons), Some(1));
        }
        for window in &windows {
            says(*window, WM_ENDSESSION, 0, reasons);
        }
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(client.exit_code(), None, "somebody said no: it goes on");

        let began = Instant::now();
        for window in windows {
            says(window, WM_ENDSESSION, 1, reasons);
        }
        let took = began.elapsed();
        // What is left is the end of a process that has stopped.
        let code = ends(&client);
        let ended = began.elapsed();
        println!("{how:?}, {reasons:#x}: answered in {took:?}, ended in {ended:?}");
        assert!(took < SYSTEM_WAITS, "it held the system up: {took:?}");
        assert_eq!(code, 0, "as after Quit");
    }

    pub fn run() -> ExitCode {
        run_one(NAME, || {
            only_the_end_is_an_end();
            let desktop = leave_the_users_desktop();
            the_client_ends_that_only_starts(&desktop);
            the_client_ends(&desktop, None, 0);
            the_client_ends(&desktop, Some(SW_SHOWMINNOACTIVE), ENDSESSION_LOGOFF);
            the_client_ends(&desktop, Some(SW_HIDE), ENDSESSION_CLOSEAPP);
            true
        })
    }
}
