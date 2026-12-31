//! What the page of a plugin costs, measured without a window.
//!
//! ```text
//! cargo run --release -p parties-ui --example plugin_page_load
//! ```
//!
//! It prints two times for each page: of [`PageBoard::show`], which is not on
//! the window's thread, and of a pass of the window: its components, its layout
//! and the list of what is drawn, without drawing it. The graphics card is
//! not in these numbers, nor are the pictures of letters.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use lurq::app::{App, Tree};
use parties_plugin_api::page::{Difference, Page, Picture};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PluginPageView},
    fixtures::plugin_pages::{
        PARTY_MS, Told, cover,
        hostile::{
            Hurt, all_moving, deep, full_of_pictures, full_of_text, long_list,
            one_picture_everywhere,
        },
        people,
    },
    theme,
};

/// How many pages follow the first one: ten seconds of 30 a second.
const PAGES: u32 = 300;
/// The same for a page that is made to hurt.
const HURTING_PAGES: u32 = 10;

struct Window {
    app: App,
    tree: Tree,
    board: PageBoard,
    page: Arc<Page>,
    party_ms: Arc<AtomicU64>,
}

impl Window {
    fn new() -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = Tree::new();
        tree.resize(1108, 708);
        let party_ms = Arc::new(AtomicU64::new(PARTY_MS));
        let time = Arc::clone(&party_ms);
        let board = PageBoard::new(PageGiven {
            time: Arc::new(move || Some(time.load(Ordering::Relaxed))),
            texts: Arc::new(Told::default()),
            touch: false,
            acts: Arc::new(|_| {}),
        });
        tree.mount_root::<PluginPageView>(&mut app, board.clone());
        tree.pass_headless(&mut app);
        board.set_people(people());
        Self {
            app,
            tree,
            board,
            page: Arc::default(),
            party_ms,
        }
    }

    /// How long `page` takes away from the window's thread and on it.
    fn show(&mut self, page: Arc<Page>) -> (Duration, Duration) {
        let started = Instant::now();
        let difference = Difference::between(&self.page, &page);
        // Whoever shows pages waits after each: here all follow at once.
        let _ = self.board.show(&page, &difference);
        self.page = page;
        (started.elapsed(), self.pass())
    }

    fn pass(&mut self) -> Duration {
        let started = Instant::now();
        self.tree.pass_headless(&mut self.app);
        if let Some(layout) = self.tree.last_layout() {
            std::hint::black_box(self.tree.resolve_quads(layout));
        }
        started.elapsed()
    }
}

/// The median and the longest of some times, in milliseconds.
fn told(mut times: Vec<Duration>) -> String {
    times.sort_unstable();
    let millis = |time: Duration| time.as_secs_f64() * 1_000.0;
    let median = times.get(times.len() / 2).copied().unwrap_or_default();
    let longest = times.last().copied().unwrap_or_default();
    format!(
        "median {:7.2} longest {:7.2}",
        millis(median),
        millis(longest)
    )
}

fn measure(name: &str, pages: u32, page: impl Fn(u32) -> Arc<Page>) {
    let mut window = Window::new();
    let (made, first) = window.show(page(0));
    println!(
        "{name}: first page: made {:.2} ms, window {:.2} ms",
        made.as_secs_f64() * 1_000.0,
        first.as_secs_f64() * 1_000.0
    );
    let next = window.pass();
    let mut made = Vec::new();
    let mut drawn = Vec::new();
    for round in 1..=pages {
        let (page, window) = window.show(page(round));
        made.push(page);
        drawn.push(window);
    }
    println!(
        "  the pass after it: {:.2} ms",
        next.as_secs_f64() * 1_000.0
    );
    println!("  {pages} pages: made {}", told(made));
    println!("  {pages} pages: window {}", told(drawn));
}

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let is_asked = |name: &str| name.contains(&*only);
    if is_asked("list") {
        for changes in [3, 30, 249] {
            let name = format!("list of 2,000 nodes, {changes} change");
            measure(&name, PAGES, |round| long_list(round, changes));
        }
    }
    for hurt in Hurt::ALL {
        let name = format!("deep {hurt:?}");
        if is_asked(&name) {
            measure(&name, HURTING_PAGES, |round| deep(hurt, round));
        }
    }
    if is_asked("turns") {
        // Nothing of one page is left on the next.
        measure("deep, turns with a list", HURTING_PAGES, |round| {
            if round.is_multiple_of(2) {
                deep(Hurt::Mixed, 0)
            } else {
                long_list(round, 3)
            }
        });
    }
    if is_asked("texts") {
        measure("256 KiB of texts", HURTING_PAGES, full_of_text);
    }
    if is_asked("moving") {
        moving();
    }
    if is_asked("pictures") {
        pictures();
        one_picture();
    }
}

/// Clocks and bars go on by themselves: ten seconds of them.
fn moving() {
    let mut window = Window::new();
    let (_, first) = window.show(all_moving());
    println!(
        "1,999 clocks and bars: first {:.2} ms",
        first.as_secs_f64() * 1_000.0
    );
    let mut clock = Instant::now();
    let mut beats = Vec::new();
    for _ in 0..600 {
        clock += Duration::from_micros(16_667);
        window.party_ms.fetch_add(17, Ordering::Relaxed);
        window.tree.set_timer_clock(Some(clock));
        let started = Instant::now();
        window.tree.tick_timers_at(clock);
        beats.push(started.elapsed() + window.pass());
    }
    // The bars hear in the first one how long they are.
    let first = beats.remove(0);
    println!(
        "  the frame after it: {:.2} ms",
        first.as_secs_f64() * 1_000.0
    );
    println!("  599 frames: {}", told(beats));
}

/// The same picture two thousand times.
fn one_picture() {
    let mut window = Window::new();
    let (_, first) = window.show(one_picture_everywhere("it.png"));
    println!(
        "1,999 places of one picture: first {:.2} ms",
        first.as_secs_f64() * 1_000.0
    );
    let picture = Picture::Packed("it.png".to_owned());
    let started = Instant::now();
    window
        .board
        .set_picture(&picture, Some(cover(1_024, [20, 40, 160], [250, 180, 90])));
    println!("  given: {}", told(vec![started.elapsed()]));
    let mut passes = Vec::new();
    for _ in 0..60 {
        passes.push(window.pass());
        std::thread::sleep(Duration::from_millis(16));
    }
    println!(
        "  {} bytes made, window meanwhile: {}",
        window.board.picture_bytes(),
        told(passes)
    );
}

/// The largest files there can be, until all that have room are there.
fn pictures() {
    let mut window = Window::new();
    let (page, names) = full_of_pictures(400.0);
    window.show(page);
    let file = cover(4_096, [20, 40, 160], [250, 180, 90]);
    println!("64 pictures of 4,096 x 4,096, {} bytes each", file.len());
    let mut taken = Vec::new();
    for name in &names {
        let started = Instant::now();
        window.board.set_picture(name, Some(file.clone()));
        taken.push(started.elapsed());
    }
    println!("  given: {}", told(taken));
    let started = Instant::now();
    let (mut held, mut since) = (0, Instant::now());
    let mut passes = Vec::new();
    while since.elapsed() < Duration::from_secs(3) {
        passes.push(window.pass());
        if window.board.picture_bytes() != held {
            held = window.board.picture_bytes();
            since = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let all = started.elapsed().saturating_sub(since.elapsed());
    println!("  {held} bytes made in {:.1} s", all.as_secs_f64());
    println!("  window meanwhile: {}", told(passes));
}
