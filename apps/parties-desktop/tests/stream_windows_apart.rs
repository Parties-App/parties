//! Several streams in windows of their own on Windows, as the system has them:
//! each opens in the shape and the size it was placed for, on none of the
//! others, keeps the proportions of its own picture while an edge is dragged,
//! and goes with its stream while the others stay what and where they are. All
//! stay while the main one is in the tray, and end with it. They open where a
//! hand reaches them, also while most of the main window is off the screen. The
//! windows are the client's own, made by the toolkit.
//!
//! The toolkit runs its loop on the main thread only, where the test harness
//! runs nothing, so this program has a `main` of its own.
//!
//! **Nothing is seen and nobody is disturbed**: the windows are on a desktop
//! that is never on the screen (`support/own_desktop.rs`). No hand drags an
//! edge either: the windows are asked what the system asks them during a drag.

#[cfg(not(windows))]
fn main() {
    println!("test result: ok. 0 passed; 0 failed; 1 ignored (these are windows of Windows)");
}

#[cfg(windows)]
#[path = "support/asked.rs"]
mod asked;

#[cfg(windows)]
#[path = "support/own_desktop.rs"]
mod own_desktop;

#[cfg(windows)]
#[path = "support/window_seen.rs"]
mod window_seen;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    on_windows::run()
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "the system is asked for its windows")]
mod on_windows {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::process::ExitCode;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use parties_desktop::os;
    use parties_ui::ShellModel;
    use parties_ui::fixtures::{self, Pictures};
    use parties_ui::model::{PopOutPlace, Proportions, ShellState};
    use parties_ui::window::{Host, StartOptions, run_with};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetWindowTextW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
        SetWindowPos, WM_SIZING, WMSZ_BOTTOMRIGHT, WMSZ_RIGHT,
    };

    use crate::own_desktop::{leave_the_users_desktop, run_one};
    use crate::window_seen::{Sides, look, monitors};

    const NAME: &str = "several_streams_have_a_window_each_and_none_minds_the_others";

    const TO_OPEN: Duration = Duration::from_secs(60);
    const TO_ANSWER: Duration = Duration::from_secs(20);
    const BETWEEN_LOOKS: Duration = Duration::from_millis(10);
    /// How long nothing may change for the windows to be done.
    const TO_SETTLE: Duration = Duration::from_millis(200);

    /// The width a first window has, in logical pixels.
    const WIDTH: u32 = 480;
    /// The pictures of the streams, each of another shape.
    const PICTURES: [(u32, u32); 4] = [(320, 180), (344, 144), (320, 240), (320, 200)];

    type Job = Box<dyn FnOnce() + Send>;

    /// The window of a stream, as the system has it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Found {
        window: isize,
        title: String,
        client: Sides,
    }

    impl Found {
        fn size(&self) -> (u32, u32) {
            size_of_sides(self.client)
        }
    }

    /// Whether the two have a place in common.
    fn lie_on(one: Sides, other: Sides) -> bool {
        one[0] < other[2] && other[0] < one[2] && one[1] < other[3] && other[1] < one[3]
    }

    /// What the two have in common; nothing is without a size.
    fn common(one: Sides, other: Sides) -> Sides {
        let (left, top) = (one[0].max(other[0]), one[1].max(other[1]));
        let (right, bottom) = (one[2].min(other[2]), one[3].min(other[3]));
        [left, top, right.max(left), bottom.max(top)]
    }

    fn pixels(sides: Sides) -> i64 {
        let (width, height) = size_of_sides(sides);
        i64::from(width) * i64::from(height)
    }

    /// What a new window of the size `new` belongs in while the main one is at
    /// `main`, on a screen of `scaling`: the part of it that the taskbar leaves
    /// on the monitor with the most of it, or all that is left of that monitor.
    fn area(main: Sides, new: (u32, u32), scaling: u32) -> Sides {
        let all = monitors().into_iter();
        let monitor = all.max_by_key(|monitor| pixels(common(main, monitor.whole)));
        let monitor = monitor.expect("there is a monitor");
        let part = common(main, monitor.work);
        let (width, height) = size_of_sides(part);
        let insets = 2 * 24 * scaling / 96;
        if width >= new.0 + insets && height >= new.1 + insets {
            part
        } else {
            monitor.work
        }
    }

    fn move_to(window: HWND, (x, y): (i32, i32)) {
        // SAFETY: a window of this thread, and numbers.
        let moved = unsafe {
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        assert_ne!(moved, 0, "the window can be moved");
    }

    fn size_of_sides([left, top, right, bottom]: Sides) -> (u32, u32) {
        let length = |from: i32, to: i32| u32::try_from(to - from).expect("a size");
        (length(left, right), length(top, bottom))
    }

    unsafe extern "system" fn note_window(window: HWND, found: LPARAM) -> i32 {
        // SAFETY: the list `windows_beside` passed, which nothing else touches
        // during the enumeration.
        unsafe { (*(found as *mut Vec<HWND>)).push(window) };
        1
    }

    /// The windows of this thread on the screen, but for `main`.
    fn windows_beside(main: HWND) -> Vec<Found> {
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the procedure is called during this call only, with the list
        // that lives as long.
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(note_window),
                (&raw mut all) as LPARAM,
            );
        }
        let titled = all.into_iter().filter(|window| *window != main);
        let titled = titled.filter_map(|window| {
            let mut title = [0_u16; 128];
            // SAFETY: the room for the title is as long as is said.
            let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
            let seen = look(window);
            (seen.shown && length > 0).then(|| Found {
                window: window as isize,
                title: String::from_utf16_lossy(&title[..length as usize]),
                client: seen.client,
            })
        });
        let mut found: Vec<Found> = titled.collect();
        found.sort_by(|one, other| one.title.cmp(&other.title));
        found
    }

    /// The size `window` gets when a hand has dragged `edge` until it is
    /// `width` wide and as high as it was.
    fn dragged(window: HWND, edge: u32, width: i32) -> (u32, u32) {
        let seen = look(window);
        let [left, top, _, bottom] = seen.outer;
        let mut asked = RECT {
            left,
            top,
            right: left + width,
            bottom,
        };
        // SAFETY: a window of this thread, and a `RECT` that lives through the
        // call, as the system sends it.
        unsafe {
            SendMessageW(
                window,
                WM_SIZING,
                edge as WPARAM,
                (&raw mut asked) as LPARAM,
            )
        };
        let frame =
            |outer: [i32; 2], client: [i32; 2]| (outer[1] - outer[0]) - (client[1] - client[0]);
        let beside = frame([left, seen.outer[2]], [seen.client[0], seen.client[2]]);
        let above = frame([top, bottom], [seen.client[1], seen.client[3]]);
        size_of_sides([
            asked.left,
            asked.top,
            asked.right - beside,
            asked.bottom - above,
        ])
    }

    /// The client's windows, as the thread of the test holds them.
    struct Stand {
        host: Host,
        jobs: Sender<Job>,
        model: ShellModel,
        state: ShellState,
        /// The windows that were open after the last step.
        open: Vec<Found>,
    }

    impl Stand {
        fn on_its_thread<T: Send + 'static>(
            &self,
            work: impl FnOnce(HWND) -> T + Send + 'static,
        ) -> T {
            let window = self.host.native().expect("the window is open");
            let (tell, told) = channel();
            self.jobs
                .send(Box::new(move || drop(tell.send(work(window as HWND)))))
                .expect("the window runs");
            self.host.wake();
            told.recv_timeout(TO_ANSWER)
                .expect("the window did what it was asked")
        }

        /// The windows of the streams once there are `count` and nothing
        /// happens to them any more.
        fn settled(&self, count: usize) -> Vec<Found> {
            let started = Instant::now();
            let (mut last, mut since) = (self.on_its_thread(windows_beside), started);
            while last.len() != count || since.elapsed() < TO_SETTLE {
                assert!(started.elapsed() < TO_ANSWER, "not {count}: {last:?}");
                std::thread::sleep(BETWEEN_LOOKS);
                let now = self.on_its_thread(windows_beside);
                if now != last {
                    (last, since) = (now, Instant::now());
                }
            }
            last
        }

        /// Puts stream `index` into a window of its own, or brings it back.
        /// Returns that window; those of the others are what they were.
        fn sets_apart(&mut self, index: usize, apart: bool) -> Found {
            self.state.watching.streams[index].popped_out = apart;
            let (model, state) = (self.model.clone(), self.state.clone());
            self.on_its_thread(move |_| model.apply(state));
            let streams = self.state.watching.streams.iter();
            let now = self.settled(streams.filter(|stream| stream.popped_out).count());
            let before = std::mem::replace(&mut self.open, now.clone());
            let (more, fewer) = if apart { (now, before) } else { (before, now) };
            let (stayed, moved): (Vec<_>, Vec<_>) =
                more.into_iter().partition(|window| fewer.contains(window));
            assert_eq!(stayed, fewer, "the others stay what and where they are");
            let [one] = &moved[..] else {
                panic!("one window for one stream: {moved:?}");
            };
            one.clone()
        }

        /// The new window of stream `index` is as it was placed.
        fn assert_opened(&self, index: usize, new: &Found) {
            let (main, scaling) = self.on_its_thread(|main| {
                // SAFETY: the call takes a handle and returns a number.
                (look(main).client, unsafe { GetDpiForWindow(main) })
            });
            let (width, height) = new.size();
            assert_eq!(width, WIDTH * scaling / 96, "{new:?}");
            assert!(shape(index).fits(width, height), "{new:?}");
            let area = area(main, (width, height), scaling);
            assert_within(new.client, area);
            // A hand reaches it: it is on a monitor, and not all of it behind
            // the taskbar.
            let monitors = monitors().into_iter();
            let mut on = monitors.filter(|monitor| lie_on(new.client, monitor.whole));
            let reached = on.any(|monitor| lie_on(new.client, monitor.work));
            assert!(reached, "nobody can reach {new:?}");
            // Two beside each other, with what lies around them.
            if size_of_sides(area).0 < (2 * WIDTH + 60) * scaling / 96 {
                println!("the screen is small: whether windows lie on another was not looked at");
                return;
            }
            let others = self.open.iter().filter(|other| *other != new);
            for other in others {
                assert!(
                    !lie_on(new.client, other.client),
                    "{new:?} lies on {other:?}"
                );
            }
        }

        /// Every window that is open keeps the shape of its own picture.
        fn assert_keep_their_shapes(&self, of: &[(usize, &Found)]) {
            assert_eq!(of.len(), self.open.len());
            for &(index, found) in of {
                for (edge, width) in [(WMSZ_RIGHT, 700), (WMSZ_BOTTOMRIGHT, 1100)] {
                    let window = found.window;
                    let (width, height) =
                        self.on_its_thread(move |_| dragged(window as HWND, edge, width));
                    assert!(
                        shape(index).fits(width, height),
                        "{}: {width} x {height}",
                        found.title
                    );
                }
            }
        }

        fn holds(&mut self) {
            let [first, second, third] = [0, 1, 2].map(|index| {
                let new = self.sets_apart(index, true);
                self.assert_opened(index, &new);
                new
            });
            self.assert_keep_their_shapes(&[(0, &first), (1, &second), (2, &third)]);
            assert_eq!(self.sets_apart(1, false), second);
            self.assert_keep_their_shapes(&[(0, &first), (2, &third)]);
            // It opens again where it was, and only once. On a small screen it
            // lay on another one: then it may open elsewhere, as large as it was.
            let again = self.sets_apart(1, true);
            assert_eq!((&again.title, again.size()), (&second.title, second.size()));
            if [&first, &third]
                .iter()
                .any(|it| lie_on(it.client, second.client))
            {
                println!("it lay on another: whether it opens where it was was not looked at");
                self.assert_opened(1, &again);
            } else {
                assert_eq!(again.client, second.client);
            }
            for index in 0..3 {
                self.sets_apart(index, false);
            }
            self.come_onto_the_screen(Corner::TopLeft, (200, 150));
            self.come_onto_the_screen(Corner::BottomRight, (200, 150));
            // As much as a screen of 1024 x 768 has of a main window that the
            // system placed there: a window has room in the part.
            self.come_onto_the_screen(Corner::BottomRight, (894, 598));
            self.stay_beside_the_tray();
        }

        /// Only `part` of the main window is on the screen, and the windows of
        /// the streams were as good as off it: each opens where a hand reaches
        /// it, and beside the others.
        fn come_onto_the_screen(&mut self, corner: Corner, part: (i32, i32)) {
            for index in 0..3 {
                self.sets_apart(index, true);
            }
            for index in 0..3 {
                self.goes_out_of_reach(index);
            }
            for index in 0..3 {
                self.sets_apart(index, false);
            }
            let (before, main) = self.on_its_thread(move |main| {
                let before = look(main).outer;
                move_to(main, corner.hung_over(size_of_sides(before), part));
                (before, look(main).client)
            });
            let on_screens = monitors().into_iter();
            let seen: i64 = on_screens.map(|it| pixels(common(main, it.whole))).sum();
            assert!(seen > 0 && seen * 2 < pixels(main), "{seen} of {main:?}");
            for index in 0..3 {
                let new = self.sets_apart(index, true);
                self.assert_opened(index, &new);
            }
            for index in 0..3 {
                self.sets_apart(index, false);
            }
            self.on_its_thread(move |main| move_to(main, (before[0], before[1])));
        }

        /// Moves the window of stream `index` off the screens but for a strip
        /// no hand takes hold of, and waits until the client knows. One of which
        /// nothing is seen is not drawn, and the client learns the place of a
        /// window as it draws it.
        fn goes_out_of_reach(&mut self, index: usize) {
            const STRIP: i32 = 20;
            let last = monitors().into_iter().max_by_key(|it| it.whole[2]);
            let [_, top, right, _] = last.expect("there is a monitor").whole;
            let away = (right - STRIP, top + 40 * index as i32);
            let stream = self.state.watching.streams[index].name();
            let place = self.model.place_of_own_window(stream);
            let PopOutPlace { x, y, .. } = place.expect("it has a window");
            let mut open = self.open.iter();
            let own = open.find(|it| (it.client[0], it.client[1]) == (x, y));
            let window = own.expect("it is where the client says").window;
            self.on_its_thread(move |_| move_to(window as HWND, away));
            let started = Instant::now();
            loop {
                let known = self
                    .model
                    .place_of_own_window(stream)
                    .map(|it| (it.x, it.y));
                if known == Some(away) {
                    break;
                }
                let waited = started.elapsed();
                assert!(waited < TO_ANSWER, "at {away:?}, the client says {known:?}");
                self.on_its_thread(|_| ());
                std::thread::sleep(BETWEEN_LOOKS);
            }
            self.open = self.settled(self.open.len());
        }

        /// The main window goes to the tray and comes back: the windows of two
        /// streams stay what and where they are, and are left open.
        fn stay_beside_the_tray(&mut self) {
            self.sets_apart(0, true);
            self.sets_apart(2, true);
            self.host.hide();
            let asked = Instant::now();
            while self.on_its_thread(|main| look(main).shown) {
                assert!(asked.elapsed() < TO_ANSWER, "it is not in the tray");
                std::thread::sleep(BETWEEN_LOOKS);
            }
            assert_eq!(self.settled(2), self.open);
            self.host.show(false);
            assert_eq!(self.settled(2), self.open);
        }
    }

    /// The corner of all screens the main window hangs over.
    #[derive(Clone, Copy, Debug)]
    enum Corner {
        TopLeft,
        BottomRight,
    }

    impl Corner {
        /// Where a window of the size `size` is of which only a corner of the
        /// size `part` is on the outermost monitor.
        fn hung_over(self, size: (u32, u32), part: (i32, i32)) -> (i32, i32) {
            let all = monitors().into_iter();
            match self {
                Self::TopLeft => {
                    let first = all.min_by_key(|it| it.whole[0]);
                    let [left, top, ..] = first.expect("there is a monitor").whole;
                    let (width, height) = (size.0 as i32, size.1 as i32);
                    (left + part.0 - width, top + part.1 - height)
                }
                Self::BottomRight => {
                    let last = all.max_by_key(|it| it.whole[2]);
                    let [.., right, bottom] = last.expect("there is a monitor").whole;
                    (right - part.0, bottom - part.1)
                }
            }
        }
    }

    fn shape(index: usize) -> Proportions {
        let (width, height) = PICTURES[index];
        Proportions::of(width, height)
    }

    fn assert_within(inner: Sides, outer: Sides) {
        let within = inner[0] >= outer[0]
            && inner[1] >= outer[1]
            && inner[2] <= outer[2]
            && inner[3] <= outer[3];
        assert!(within, "{inner:?} is not over {outer:?}");
    }

    /// Opens the client's windows, and takes them through [`Stand::holds`].
    fn windows_hold() -> bool {
        leave_the_users_desktop();
        let state = fixtures::glass_canvas(&Pictures::none(), PICTURES.len());
        let model = ShellModel::new(state.clone());
        model.set_stream_surfaces(fixtures::canvas_pictures(&state, &PICTURES));
        let (jobs, work): (Sender<Job>, Receiver<Job>) = channel();
        let work = Mutex::new(work);
        let held = Arc::new(Mutex::new(false));
        let (told, shown) = (Arc::clone(&held), model.clone());
        run_with(
            shown,
            StartOptions {
                without_focus: true,
                stream_windows: os::stream_windows(),
                on_start: Some(Box::new(move |host: Host| {
                    std::thread::spawn(move || {
                        wait_until_open(&host);
                        let mut stand = Stand {
                            host: host.clone(),
                            jobs,
                            model,
                            state,
                            open: Vec::new(),
                        };
                        let went = catch_unwind(AssertUnwindSafe(|| stand.holds()));
                        *told.lock().unwrap_or_else(PoisonError::into_inner) = went.is_ok();
                        host.close();
                        std::thread::sleep(TO_ANSWER);
                        eprintln!("the main window closed, and the others held the client");
                        std::process::exit(1);
                    });
                })),
                on_wake: Some(Arc::new(move || {
                    let work = work.lock().unwrap_or_else(PoisonError::into_inner);
                    work.try_iter().for_each(|job| job());
                })),
                ..StartOptions::default()
            },
        );
        // The loop of all the windows is over, though two of the others were
        // open when the main one closed: the client ends, and they with it.
        let held = held.lock().unwrap_or_else(PoisonError::into_inner);
        *held
    }

    fn wait_until_open(host: &Host) {
        let started = Instant::now();
        while host.native().is_none() {
            if started.elapsed() > TO_OPEN {
                eprintln!("the window did not open");
                std::process::exit(1);
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
    }

    pub fn run() -> ExitCode {
        run_one(NAME, windows_hold)
    }
}
