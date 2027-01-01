//! What the page of a plugin costs, measured without a window.
//!
//! ```text
//! cargo run --release -p parties-ui --example plugin_page_load
//! ```
//!
//! It prints what each page costs by itself: the time of [`PageBoard::show`],
//! which is not on the window's thread, and of the window until the page is
//! drawn: its components, its layout and the list of what is drawn, without
//! drawing it. The graphics card is not in these numbers, nor are the pictures of
//! letters.
//!
//! Then it lets pages come by the clock, 30 times a second, and prints how much of
//! its time the window worked, and the longest of its passes.

#[path = "plugin_page_load/scenes.rs"]
mod scenes;

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx},
    components::{Column, Stack},
    layout::quad::QuadContent,
    node::Element,
};
use parties_plugin_api::page::{Page, Picture};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{
        PARTY_MS, Told, cover,
        hostile::{
            Flicker, Hurt, all_moving, another_first, crowded_out, crowding_messages, deep,
            flickering, full_of_pictures, full_of_text, long_list, new_first,
            one_member_everywhere, one_picture_everywhere, other_width,
        },
        many::{Kind, MOST, Other, crowd, crowded, many, names, pictured_people, seated},
        people,
    },
    theme::{self, LightId, Tokens},
};

/// How many pages follow the first one: ten seconds of 30 a second.
const PAGES: u32 = 300;
/// The same for a page that is made to hurt.
const HURTING_PAGES: u32 = 10;
/// How long pages come by the clock, in seconds, unless `SECONDS` says it.
const LONG: f32 = 4.0;
/// Between two of them.
const BETWEEN: Duration = Duration::from_millis(33);
/// Between two frames of the window.
const FRAME: Duration = Duration::from_millis(16);

/// The pages of the window, one below the other.
struct Room;

#[derive(Clone)]
struct RoomProps(Vec<PageBoard>);

/// It is mounted once.
impl PartialEq for RoomProps {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Room {
    type Props = RoomProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        ctx.provide_if_changed(Tokens::for_light(LightId::default()));
        let boards = ctx.props::<RoomProps>().0.clone();
        let high = 708.0 / boards.len() as f32;
        let pages = (0..).zip(boards).map(|(at, board)| {
            let key: String = format!("page {at}");
            let view = Element::component_keyed::<PluginPageView>(key, board);
            Stack::new().size(1_108.0, high).child(view)
        });
        Column::new().with_children(pages)
    }
}

struct Window {
    app: App,
    tree: Tree,
    boards: Vec<PageBoard>,
    party_ms: Arc<AtomicU64>,
}

impl Window {
    /// A page that has no other beside it and is drawn when it comes: for its
    /// turns the time stands still.
    fn alone() -> Self {
        let now = Instant::now();
        Self::with(1, |given| {
            PageBoard::among(given, &PageTurns::by(move || now))
        })
    }

    /// So many pages, which take their turns by the clock.
    fn of(count: usize) -> Self {
        Self::with(count, PageBoard::new)
    }

    fn with(count: usize, board: impl Fn(PageGiven) -> PageBoard) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = Tree::new();
        tree.resize(1_108, 708);
        let party_ms = Arc::new(AtomicU64::new(PARTY_MS));
        let given = || {
            let time = Arc::clone(&party_ms);
            PageGiven {
                time: Arc::new(move || Some(time.load(Ordering::Relaxed))),
                texts: Arc::new(Told {
                    messages: crowding_messages().into_iter().collect(),
                    ..Told::default()
                }),
                touch: false,
                acts: Arc::new(|_| true),
            }
        };
        let boards: Vec<PageBoard> = (0..count).map(|_| board(given())).collect();
        tree.mount_root::<Room>(&mut app, RoomProps(boards.clone()));
        tree.pass_headless(&mut app);
        for board in &boards {
            board.set_people(people());
        }
        Self {
            app,
            tree,
            boards,
            party_ms,
        }
    }

    /// How long `page` takes away from the window's thread and on it.
    fn show(&mut self, page: &Arc<Page>) -> (Duration, Duration) {
        let started = Instant::now();
        self.boards[0].show(page);
        (started.elapsed(), self.settle())
    }

    /// How long the window works until all that is asked for is drawn.
    fn settle(&mut self) -> Duration {
        let now = Instant::now();
        (0..4).map(|_| self.frame(now)).sum()
    }

    /// As the window of the client: it draws only what changes.
    fn frame(&mut self, now: Instant) -> Duration {
        let took = self.tick(now);
        let changes_at = self.tree.next_timeline_change();
        if !self.tree.needs_redraw() && changes_at.is_none_or(|at| at > now + FRAME) {
            return took;
        }
        took + self.pass()
    }

    fn pass(&mut self) -> Duration {
        let started = Instant::now();
        self.tree.pass_headless(&mut self.app);
        if let Some(layout) = self.tree.last_layout() {
            std::hint::black_box(self.tree.resolve_quads(layout));
        }
        started.elapsed()
    }

    /// How many pictures are drawn.
    fn pictures(&self) -> usize {
        let layout = self.tree.last_layout().expect("a pass was made");
        let quads = self.tree.resolve_quads(layout);
        let quads = quads.iter();
        let pictures = quads.filter(|quad| matches!(quad.content, QuadContent::Image { .. }));
        pictures.count()
    }

    fn tick(&mut self, now: Instant) -> Duration {
        let started = Instant::now();
        self.tree.tick_timers_at(now);
        started.elapsed()
    }
}

/// The median and the longest of some times, in milliseconds.
fn told(times: &mut [Duration]) -> String {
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
    let mut window = Window::alone();
    let (made, first) = window.show(&page(0));
    println!(
        "{name}: first page: made {:.2} ms, window {:.2} ms",
        made.as_secs_f64() * 1_000.0,
        first.as_secs_f64() * 1_000.0
    );
    let mut made = Vec::new();
    let mut drawn = Vec::new();
    for round in 1..=pages {
        let (page, window) = window.show(&page(round));
        made.push(page);
        drawn.push(window);
    }
    println!("  {pages} pages: made {}", told(&mut made));
    println!("  {pages} pages: window {}", told(&mut drawn));
}

/// `change` is called for each page of the window, 30 times a second. It answers
/// with the window as it is then.
fn share(name: &str, count: usize, change: impl Fn(&PageBoard, u32)) -> Window {
    let long = std::env::var("SECONDS").ok();
    let long = long.and_then(|long| long.parse().ok()).unwrap_or(LONG);
    let long = Duration::from_secs_f32(long);
    let mut window = Window::of(count);
    let boards = window.boards.clone();
    let changes = |round: u32| {
        for (board, at) in boards.iter().zip(0_u32..) {
            change(board, round + at);
        }
    };
    changes(0);
    // What the first drawing costs is said for each page by itself.
    let begins = Instant::now();
    while begins.elapsed() < long / 4 {
        window.frame(Instant::now());
        std::thread::sleep(FRAME);
    }
    let begun = Instant::now();
    let mut passes = Vec::new();
    let (mut round, mut given) = (0, Instant::now());
    while begun.elapsed() < long {
        if given.elapsed() >= BETWEEN {
            given = Instant::now();
            round += 1;
            changes(round);
        }
        let party_ms = PARTY_MS + begun.elapsed().as_millis() as u64;
        window.party_ms.store(party_ms, Ordering::Relaxed);
        let took = window.frame(Instant::now());
        passes.push(took);
        std::thread::sleep(FRAME.saturating_sub(took));
    }
    let busy: Duration = passes.iter().sum();
    let longest = passes.iter().max().copied().unwrap_or_default();
    println!(
        "{name}: the window works {:3.0} % of its time, longest {:.1} ms",
        100.0 * busy.as_secs_f64() / begun.elapsed().as_secs_f64(),
        longest.as_secs_f64() * 1_000.0
    );
    window
}

/// Each of these changes little and costs the window much, or is one of many.
fn shares() {
    share("one new before 1,999 texts", 1, |board, round| {
        board.show(&new_first(round, 1_999));
    });
    share("another one before 1,999 symbols", 1, |board, round| {
        board.show(&another_first(round, 1_999));
    });
    share("another width for 256 KiB of texts", 1, |board, round| {
        board.show(&other_width(round, 260));
    });
    share("1,900 texts crowded out and back", 1, |board, round| {
        // One way and back, but not in step: a page that has its turn at each
        // second change would find the one that is drawn already.
        board.show(&crowded_out(round.count_ones()));
    });
    for what in Flicker::ALL {
        let pages = [0, 1, 2, 3, 4].map(|round| flickering(what, round, 1_999));
        share(&format!("{what:?} of 1,999 nodes"), 1, |board, round| {
            board.show(&pages[round as usize % pages.len()]);
        });
    }
    let everywhere = one_member_everywhere();
    share("1,999 faces of one who speaks", 1, |board, round| {
        if round == 0 {
            board.show(&everywhere);
        }
        let speaks = round.is_multiple_of(2).then_some(1);
        board.set_speaking(speaks.into_iter().collect());
    });
    // They are made before: that is not the window's work.
    let pages: Vec<_> = (0..6)
        .map(|round| match round % 2 {
            0 => deep(Hurt::Mixed, round),
            _ => long_list(round, 249),
        })
        .collect();
    for count in [1, 2, 4] {
        let name = format!("{count} full pages, each new all the time");
        share(&name, count, |board, round| {
            board.show(&pages[round as usize % pages.len()]);
        });
    }
}

/// Every kind of thing a page has, as many of it as there can be and each another
/// one each time, on one page and on several. Only those whose names have all
/// the words that follow `kinds`: `kinds Face Opacity 4`.
fn kinds() {
    let words: Vec<String> = std::env::args().skip(2).collect();
    let is_asked = |name: &str| {
        let mut of_name = name.split(' ');
        words.iter().all(|word| of_name.any(|own| own == word))
    };
    let file = cover(64, [20, 40, 160], [250, 180, 90]);
    for kind in Kind::ALL {
        for count in [1, 2, 4] {
            for other in Other::ALL {
                let name = format!("{kind:?} {other:?} {count}");
                if !is_asked(&name) {
                    continue;
                }
                let pages = [0, 1, 2, 3, 4].map(|round| many(kind, other, MOST, round));
                share(&name, count, |board, round| {
                    board.show(&pages[round as usize % pages.len()]);
                    // Each board has its first page in one of these rounds.
                    if round < count as u32 {
                        board.set_people(pictured_people());
                        for name in names(kind) {
                            board.set_picture(&name, Some(file.clone()));
                        }
                    }
                });
            }
            // What no page says, and the turns of all of them have to hold.
            let name = format!("{kind:?} Speaks {count}");
            if kind == Kind::Face && is_asked(&name) {
                let page = many(kind, Other::Content, MOST, 0);
                share(&name, count, |board, round| {
                    if round < count as u32 {
                        board.set_people(pictured_people());
                        board.show(&page);
                    }
                    let all = (1..=6).filter(|_| round.is_multiple_of(2));
                    board.set_speaking(all.collect());
                });
            }
        }
    }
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
    if is_asked("share") {
        shares();
    }
    if is_asked("kinds") {
        kinds();
    }
    if is_asked("moving") {
        moving();
    }
    if is_asked("scenes") {
        scenes::all();
    }
    if is_asked("crowds") {
        crowds();
    }
    if is_asked("seats") {
        seats();
    }
    if is_asked("pictures") {
        pictures();
        one_picture();
    }
}

/// A page that stands still and shows many members, each with another picture,
/// until nothing of it changes any more, or twenty seconds. A number behind
/// `crowds` chooses one of them: what is decoded for one is there for the next.
fn crowds() {
    const SIDE: u32 = 256;
    const LONGEST: Duration = Duration::from_secs(20);
    const STILL: Duration = Duration::from_secs(4);
    let only = std::env::args().nth(2).and_then(|only| only.parse().ok());
    let all = [
        (400, &[96.0][..], 1),
        (999, &[20.0, 30.0], 1),
        (1_999, &[20.0], 1),
        (1_999, &[20.0], 4),
        (1_999, &[96.0], 1),
        (999, &[96.0, 64.0], 1),
        (999, &[96.0, 64.0], 2),
    ];
    for (at, (count, sizes, pages)) in all.into_iter().enumerate() {
        if only.is_some_and(|only: usize| only != at) {
            continue;
        }
        let people = crowd(count, SIDE);
        let page = crowded(count, sizes);
        let mut window = Window::of(pages);
        for board in &window.boards {
            board.set_people(people.clone());
            board.show(&page);
        }
        let begun = Instant::now();
        let (mut drawn, mut since, mut works) = (0, Duration::ZERO, Duration::ZERO);
        let mut passes = Vec::new();
        while begun.elapsed() < LONGEST.min(works + STILL) {
            let took = window.frame(Instant::now());
            passes.push(took);
            let pictures = window.pictures();
            if pictures != drawn {
                (drawn, since) = (pictures, begun.elapsed());
            }
            if took > Duration::from_micros(500) {
                works = begun.elapsed();
            }
            std::thread::sleep(FRAME.saturating_sub(took));
        }
        let (busy, all): (Duration, _) = (passes.iter().sum(), begun.elapsed());
        let longest = passes.iter().max().copied().unwrap_or_default();
        println!(
            "{count} members in {sizes:?} on {pages}: {drawn} pictures after {:.2} s, {} decoded, \
             {} bytes; the window works {:.2} s of {:.1}, longest {:.1} ms",
            since.as_secs_f64(),
            window.boards[0].faces_decoded(),
            window.boards[0].face_bytes(),
            busy.as_secs_f64(),
            all.as_secs_f64(),
            longest.as_secs_f64() * 1_000.0
        );
    }
}

/// Each member has another picture, and all of them move one seat on with each
/// page.
fn seats() {
    let people = crowd(1_999, 256);
    let pages = [0, 1, 2, 3, 4].map(|by| seated(1_999, 20.0, by));
    for count in [1, 4] {
        let name = format!("1,999 members who change seats, {count}");
        let window = share(&name, count, |board, round| {
            if round < count as u32 {
                board.set_people(people.clone());
            }
            board.show(&pages[round as usize % pages.len()]);
        });
        let decoded = window.boards[0].faces_decoded();
        println!("  {} pictures, {decoded} decoded", window.pictures());
    }
}

/// Clocks and bars go on by themselves: ten seconds of them.
fn moving() {
    let mut window = Window::alone();
    let (_, first) = window.show(&all_moving());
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
        beats.push(window.frame(clock));
    }
    // The bars hear in the first one how long they are.
    let first = beats.remove(0);
    println!(
        "  the frame after it: {:.2} ms",
        first.as_secs_f64() * 1_000.0
    );
    println!("  599 frames: {}", told(&mut beats));
}

/// The same picture two thousand times.
fn one_picture() {
    let mut window = Window::alone();
    let (_, first) = window.show(&one_picture_everywhere("it.png"));
    println!(
        "1,999 places of one picture: first {:.2} ms",
        first.as_secs_f64() * 1_000.0
    );
    let picture = Picture::Packed("it.png".to_owned());
    let started = Instant::now();
    window.boards[0].set_picture(&picture, Some(cover(1_024, [20, 40, 160], [250, 180, 90])));
    println!("  given: {}", told(&mut [started.elapsed()]));
    let mut passes = Vec::new();
    for _ in 0..60 {
        passes.push(window.frame(Instant::now()));
        std::thread::sleep(Duration::from_millis(16));
    }
    println!(
        "  {} bytes made, window meanwhile: {}",
        window.boards[0].picture_bytes(),
        told(&mut passes)
    );
}

/// The largest files there can be, until all that have room are there.
fn pictures() {
    let mut window = Window::alone();
    let (page, names) = full_of_pictures(400.0);
    window.show(&page);
    let file = cover(4_096, [20, 40, 160], [250, 180, 90]);
    println!("64 pictures of 4,096 x 4,096, {} bytes each", file.len());
    let mut taken = Vec::new();
    for name in &names {
        let started = Instant::now();
        window.boards[0].set_picture(name, Some(file.clone()));
        taken.push(started.elapsed());
    }
    println!("  given: {}", told(&mut taken));
    let started = Instant::now();
    let (mut held, mut since) = (0, Instant::now());
    let mut passes = Vec::new();
    while since.elapsed() < Duration::from_secs(3) {
        passes.push(window.frame(Instant::now()));
        if window.boards[0].picture_bytes() != held {
            held = window.boards[0].picture_bytes();
            since = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let all = started.elapsed().saturating_sub(since.elapsed());
    println!("  {held} bytes made in {:.1} s", all.as_secs_f64());
    println!("  window meanwhile: {}", told(&mut passes));
}
