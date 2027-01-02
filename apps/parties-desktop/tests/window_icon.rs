//! Every window of the client on Windows has the icon of the program from
//! the moment it is seen: the main one and the one of a popped-out stream
//! (`os::windows::win32::window_icon`). The windows are the client's own,
//! made by the toolkit, and each is asked as the taskbar asks it.
//!
//! The toolkit runs its loop on the main thread only, and once in a program:
//! this one has a `main` of its own and starts itself for each way the client
//! starts. This program has no icon, so it takes that of `parties.exe`. Last
//! it starts `parties.exe` itself, whose window has to have it as well.
//!
//! **Nothing is seen and nobody is disturbed**: the windows are on a desktop
//! that is never on the screen (`support/own_desktop.rs`).

#[cfg(not(windows))]
fn main() {
    println!("test result: ok. 0 passed; 0 failed; 1 ignored (the icon is a matter of Windows)");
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
#[path = "support/window_seen.rs"]
mod window_seen;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    on_windows::run()
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "windows are asked for their icons, and moved")]
mod on_windows {
    use core::cell::RefCell;
    use core::ptr;
    use std::collections::BTreeSet;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::process::{Command, ExitCode};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use parties_desktop::os::windows::win32::window_icon;
    use parties_ui::ShellModel;
    use parties_ui::fixtures::{self, Pictures};
    use parties_ui::window::{Host, StartOptions, run_with};
    use windows_sys::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
        RGBQUAD, ReleaseDC,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CWPSTRUCT, CallNextHookEx, GetIconInfo, HC_ACTION, HICON, ICON_BIG, ICON_SMALL, ICONINFO,
        IDI_APPLICATION, LoadIconW, SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER, SendMessageW, SetWindowPos, SetWindowsHookExW, WH_CALLWNDPROC, WM_DPICHANGED,
        WM_GETICON, WM_SETICON, WM_SHOWWINDOW,
    };

    use crate::own_desktop::{leave_the_users_desktop, run_one};
    use crate::started::Client;
    use crate::window_seen::{look, monitors};

    const NAME: &str = "every_window_has_the_icon_of_the_program_once_it_is_seen";

    /// Says to this program, started by itself, how the client starts.
    const START: &str = "PARTIES_TEST_WINDOW_ICON_START";
    /// In the tray, and shown later.
    const HIDDEN: &str = "hidden";
    /// Without the focus: the toolkit shows such a window as it makes it,
    /// before it hands it to anybody.
    const UNFOCUSED: &str = "unfocused";

    /// How long the windows get to open.
    const TO_OPEN: Duration = Duration::from_secs(60);
    const BETWEEN_LOOKS: Duration = Duration::from_millis(20);

    /// The icon the client's windows are to have.
    const ICON_FILE: &[u8] = include_bytes!("../../parties-setup/res/parties.ico");

    /// The two icons of a window, and how large each is at a scaling.
    const KINDS: [(u32, i32); 2] = [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)];

    /// The answers of a window, in the order of [`KINDS`].
    type Icons = [HICON; 2];

    thread_local! {
        /// Each window of this thread that was shown, and its icons at the
        /// moment right before.
        static SHOWN: RefCell<Vec<(HWND, Icons)>> = const { RefCell::new(Vec::new()) };
    }

    fn icons_of(window: HWND) -> Icons {
        KINDS.map(|(kind, _)| {
            // SAFETY: a message of two numbers, which any window answers.
            unsafe { SendMessageW(window, WM_GETICON, kind as WPARAM, 0) as HICON }
        })
    }

    /// Notes the icons of a window that is about to be shown.
    unsafe extern "system" fn note_shown(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY: the second parameter of this hook points to a message
            // the system holds for the length of the call.
            let sent = unsafe { &*(lparam as *const CWPSTRUCT) };
            if sent.message == WM_SHOWWINDOW && sent.wParam != 0 {
                let icons = icons_of(sent.hwnd);
                SHOWN.with_borrow_mut(|shown| shown.push((sent.hwnd, icons)));
            }
        }
        // SAFETY: the values are passed on as the system gave them.
        unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
    }

    /// `parties.exe`, for its resources alone. It stays loaded.
    fn client() -> HMODULE {
        let path: Vec<u16> = concat!(env!("CARGO_BIN_EXE_parties"), "\0")
            .encode_utf16()
            .collect();
        // SAFETY: the name is zero-terminated and lives through the call, and
        // the flags say that nothing of the file is run.
        let module = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )
        };
        assert!(!module.is_null(), "{}", std::io::Error::last_os_error());
        module
    }

    /// The drawing of the `.ico` file that is `side` pixels wide: blue,
    /// green, red and alpha of each, the bottom row first. `None` for a side
    /// it has no drawing of.
    fn drawing(side: i32) -> Option<Vec<u8>> {
        let count = usize::from(ICON_FILE[4]);
        let entry = ICON_FILE[6..]
            .chunks_exact(16)
            .take(count)
            .find(|entry| i32::from(entry[0]) == side)?;
        let start = u32::from_le_bytes(entry[12..16].try_into().expect("four")) as usize;
        let header = size_of::<BITMAPINFOHEADER>();
        let length = usize::try_from(side * side * 4).expect("a side");
        Some(ICON_FILE[start + header..][..length].to_vec())
    }

    /// The pixels of `icon`, as [`drawing`] has them, if it is `side` pixels
    /// wide and high.
    fn pixels(icon: HICON, side: i32) -> Option<Vec<u8>> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 0,
            biHeight: 0,
            biPlanes: 0,
            biBitCount: 0,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let black = RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        };
        let mut info = BITMAPINFO {
            bmiHeader: header,
            bmiColors: [black],
        };
        let mut parts = ICONINFO {
            fIcon: 0,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: ptr::null_mut(),
            hbmColor: ptr::null_mut(),
        };
        let mut found = vec![0_u8; usize::try_from(side * side * 4).expect("a side")];
        // SAFETY: each structure is a valid place for what its call writes.
        // Without room for the pixels the first `GetDIBits` writes the
        // header alone; the second is asked for as many as there is room
        // for. The bitmaps are this function's to delete.
        unsafe {
            assert!(GetIconInfo(icon, &raw mut parts) != 0, "an icon");
            let screen = GetDC(ptr::null_mut());
            let asked = |rows: u32, room: *mut u8, info: &mut BITMAPINFO| {
                let info = ptr::from_mut(info);
                GetDIBits(
                    screen,
                    parts.hbmColor,
                    0,
                    rows,
                    room.cast(),
                    info,
                    DIB_RGB_COLORS,
                )
            };
            assert!(asked(0, ptr::null_mut(), &mut info) != 0, "a bitmap");
            let own = (info.bmiHeader.biWidth, info.bmiHeader.biHeight);
            info.bmiHeader = BITMAPINFOHEADER {
                biWidth: side,
                biHeight: side,
                biPlanes: 1,
                biBitCount: 32,
                ..header
            };
            let fits = own == (side, side);
            if fits {
                let rows = side as u32;
                assert_eq!(
                    asked(rows, found.as_mut_ptr(), &mut info),
                    side,
                    "every row"
                );
            }
            ReleaseDC(ptr::null_mut(), screen);
            DeleteObject(parts.hbmColor);
            DeleteObject(parts.hbmMask);
            fits.then_some(found)
        }
    }

    /// `icons` are those of the program at the scaling `window` has now.
    fn assert_the_programs(icons: Icons, window: HWND, when: &str) {
        // SAFETY: the call takes a handle and returns a number.
        let scaling = unsafe { GetDpiForWindow(window) };
        for ((_, metric), icon) in KINDS.into_iter().zip(icons) {
            // SAFETY: the call takes two numbers and returns one.
            let side = unsafe { GetSystemMetricsForDpi(metric, scaling) };
            assert!(!icon.is_null(), "{when}: no icon of {side} pixels");
            let found = pixels(icon, side);
            assert!(
                found.is_some(),
                "{when}: the icon is not {side} pixels wide"
            );
            match drawing(side) {
                Some(drawing) => assert!(found == Some(drawing), "{when}: another icon"),
                None => println!("no drawing of {side} pixels: only the size was compared"),
            }
        }
    }

    /// The icons follow `window` onto every monitor.
    fn assert_follows(window: HWND, scalings: &mut BTreeSet<u32>) {
        for monitor in monitors() {
            let [left, top, ..] = monitor.work;
            // SAFETY: a window of this thread; the rest are numbers.
            unsafe {
                SetWindowPos(
                    window,
                    ptr::null_mut(),
                    left + 20,
                    top + 30,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                scalings.insert(GetDpiForWindow(window));
            }
            let at = look(window).outer;
            assert!(at[0] >= monitor.whole[0] && at[0] < monitor.whole[2]);
            assert_the_programs(icons_of(window), window, &format!("on {monitor:?}"));
        }
    }

    /// Told that its scaling changed, a window gets the icons again, whatever
    /// it had: the monitors of this computer may all have the same scaling,
    /// and then no change of it is seen above.
    fn assert_gets_them_again(window: HWND) {
        let place = look(window).outer;
        // SAFETY: a window of this thread; the icon is one of the system's,
        // and the place a `RECT`, four numbers that live through the call.
        unsafe {
            let stock = LoadIconW(ptr::null_mut(), IDI_APPLICATION);
            for (kind, _) in KINDS {
                SendMessageW(window, WM_SETICON, kind as WPARAM, stock as LPARAM);
            }
            assert_eq!(icons_of(window), [stock; 2], "the stock icon");
            let scaling = GetDpiForWindow(window) as WPARAM;
            let both = scaling << 16 | scaling;
            SendMessageW(window, WM_DPICHANGED, both, place.as_ptr() as LPARAM);
        }
        assert_the_programs(icons_of(window), window, "told of a scaling");
    }

    /// Looks at the windows, on their thread. `false` until both are open.
    fn checked(host: &Host) -> bool {
        let main = host.native().expect("the window is made") as HWND;
        let shown = || SHOWN.with_borrow(Vec::clone);
        if !shown().iter().any(|(window, _)| *window != main) {
            return false;
        }
        if host.is_hidden() {
            assert!(!look(main).shown);
            assert_the_programs(icons_of(main), main, "in the tray");
            host.show(false);
            return false;
        }
        let shown = shown();
        let different: BTreeSet<_> = shown.iter().map(|(window, _)| *window).collect();
        if !different.contains(&main) {
            return false;
        }
        assert_eq!(different.len(), 2, "the main window and the stream's");
        for (window, icons) in shown {
            assert_the_programs(icons, window, "as it is shown");
        }
        let mut scalings = BTreeSet::new();
        for window in different {
            assert_follows(window, &mut scalings);
            assert_gets_them_again(window);
        }
        println!("scalings the windows were at: {scalings:?}");
        true
    }

    /// Opens the client's windows as after `start`, and looks at them.
    fn windows_hold(start: &str) -> bool {
        leave_the_users_desktop();
        let host: Arc<Mutex<Option<Host>>> = Arc::default();
        let held: Arc<Mutex<Option<bool>>> = Arc::default();
        let (opening, seen) = (Arc::clone(&host), Arc::clone(&held));
        run_with(
            ShellModel::new(fixtures::glass_pop_out(&Pictures::none())),
            StartOptions {
                hidden: start == HIDDEN,
                without_focus: start == UNFOCUSED,
                on_start: Some(Box::new(move |started: Host| {
                    // SAFETY: the module is never unloaded, and the hook is a
                    // function of this program on this thread.
                    let (given, hook) = unsafe {
                        (
                            window_icon::give_to_windows_from(client()),
                            SetWindowsHookExW(
                                WH_CALLWNDPROC,
                                Some(note_shown),
                                ptr::null_mut(),
                                GetCurrentThreadId(),
                            ),
                        )
                    };
                    assert!(given && !hook.is_null());
                    *opening.lock().unwrap_or_else(PoisonError::into_inner) = Some(started.clone());
                    std::thread::spawn(move || keep_looking(&started));
                })),
                on_wake: Some(Arc::new(move || {
                    let host = host.lock().unwrap_or_else(PoisonError::into_inner);
                    let host = host.as_ref().expect("it started");
                    let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
                    if held.is_some() {
                        return;
                    }
                    let look = catch_unwind(AssertUnwindSafe(|| checked(host)));
                    if !matches!(look, Ok(false)) {
                        *held = Some(look.is_ok());
                        host.close();
                    }
                })),
                ..StartOptions::default()
            },
        );
        let held = seen.lock().unwrap_or_else(PoisonError::into_inner);
        held.unwrap_or(false)
    }

    /// Has the thread of the windows look at them again and again.
    fn keep_looking(host: &Host) {
        let started = Instant::now();
        while started.elapsed() < TO_OPEN {
            std::thread::sleep(BETWEEN_LOOKS);
            if host.native().is_some() {
                host.wake();
            }
        }
        eprintln!("the windows did not open");
        std::process::exit(1);
    }

    /// Whether this program, started again to `start` the client, found
    /// everything as it should be.
    fn holds_after(start: &str) -> bool {
        let program = std::env::current_exe().expect("this program is a file");
        let ended = Command::new(program).env(START, start).status();
        let held = ended.is_ok_and(|status| status.success());
        println!("started {start}: {}", if held { "ok" } else { "FAILED" });
        held
    }

    /// Whether the window of the client, as `main` starts it, has the icon:
    /// everything above asks for it by itself.
    fn the_client_has_it() -> bool {
        let data = tempfile::tempdir().expect("a directory");
        let client = Client::start_on(&leave_the_users_desktop(), data.path());
        let started = Instant::now();
        let window = loop {
            if let Some(window) = client.window() {
                break window;
            }
            assert_eq!(client.exit_code(), None, "the client ended by itself");
            assert!(started.elapsed() < TO_OPEN, "the client did not open");
            std::thread::sleep(BETWEEN_LOOKS);
        };
        assert_the_programs(icons_of(window), window, "the client itself");
        println!("the client itself: ok");
        true
    }

    pub fn run() -> ExitCode {
        if let Ok(start) = std::env::var(START) {
            return ExitCode::from(u8::from(!windows_hold(&start)));
        }
        run_one(NAME, || {
            [HIDDEN, UNFOCUSED].map(holds_after) == [true; 2] && the_client_has_it()
        })
    }
}
