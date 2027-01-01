//! All pages of the client together have a third of the time of the window's
//! thread. The clock here is the test's own: a pass in which something of a page
//! is drawn takes as long as the test says, on any computer.

mod common;

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::{
    page::{nodes_drawn, pressed},
    tree_for,
};
use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx},
    components::{Column, Stack},
    core::Signal,
    node::Element,
};
use parties_plugin_api::page::{Action, Page, TextRole, Weight};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{
        PARTY_MS, Thing, Told,
        hostile::{
            Flicker, another_first, crowded_out, crowding_messages, flickering, new_first,
            one_member_everywhere, other_width,
        },
    },
    theme::{self, LightId, Tokens},
};

/// What a pass costs in which something of a page is drawn.
const COST: Duration = Duration::from_millis(40);
/// Between two frames of the window.
const FRAME: Duration = Duration::from_millis(4);
/// Between two pages: they come 30 times a second at most.
const PAGES: Duration = Duration::from_millis(33);

type Clock = Arc<Mutex<Instant>>;

fn now(clock: &Clock) -> Instant {
    *clock.lock().expect("no panic")
}

/// The pages of a window, one below the other.
struct Room;

#[derive(Clone)]
struct RoomProps(Signal<Vec<PageBoard>>);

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
        let boards = ctx.props::<RoomProps>().0.get();
        let pages = (0..).zip(boards).map(|(at, board)| {
            let key: String = format!("page {at}");
            let view = Element::component_keyed::<PluginPageView>(key, board);
            Stack::new().size(400.0, 200.0).child(view)
        });
        Column::new().with_children(pages)
    }
}

struct Window {
    app: App,
    tree: Tree,
    clock: Clock,
    boards: Signal<Vec<PageBoard>>,
    /// How long it drew pages.
    busy: Duration,
    /// How many nodes it drew in each pass that drew any.
    drawn: Vec<usize>,
}

impl Window {
    fn new(clock: &Clock, boards: &[PageBoard]) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = tree_for(&app, false);
        tree.resize(800, 1_000);
        let boards = Signal::new(boards.to_vec());
        tree.set_timer_clock(Some(now(clock)));
        tree.set_animation_clock(Some(now(clock)));
        tree.mount_root::<Room>(&mut app, RoomProps(boards.clone()));
        Self {
            app,
            tree,
            clock: Arc::clone(clock),
            boards,
            busy: Duration::ZERO,
            drawn: Vec::new(),
        }
    }

    fn sets_clock(&mut self, by: Duration) {
        let now = {
            let mut clock = self.clock.lock().expect("no panic");
            *clock += by;
            *clock
        };
        self.tree.set_timer_clock(Some(now));
        self.tree.set_animation_clock(Some(now));
        self.tree.tick_timers_at(now);
    }

    /// The window draws once and waits for the next frame.
    fn frame(&mut self) {
        // A frame of a colour that blends costs as well, and draws no node anew.
        let is_blending = self.tree.next_timeline_change().is_some();
        let profiling = self.tree.profiling_handle();
        let (tree, app) = (&mut self.tree, &mut self.app);
        let drawn = nodes_drawn(&profiling, || {
            tree.pass_headless(app);
        });
        let cost = if drawn > 0 || is_blending {
            COST
        } else {
            Duration::ZERO
        };
        if drawn > 0 {
            self.drawn.push(drawn);
        }
        self.busy += cost;
        self.sets_clock(cost);
        self.sets_clock(FRAME);
    }

    fn goes_on(&mut self, long: Duration) {
        let until = now(&self.clock) + long;
        while now(&self.clock) < until {
            self.frame();
        }
    }

    fn reads(&self) -> Vec<String> {
        let nodes = common::audit::nodes(&self.tree);
        nodes.into_iter().filter_map(|node| node.text).collect()
    }
}

/// Pages that share the thread of a window by this clock.
struct Pages {
    clock: Clock,
    turns: PageTurns,
    acts: Arc<Mutex<Vec<Action>>>,
}

impl Pages {
    fn new() -> Self {
        let clock: Clock = Arc::new(Mutex::new(Instant::now()));
        let goes_by = Arc::clone(&clock);
        Self {
            clock,
            turns: PageTurns::by(move || now(&goes_by)),
            acts: Arc::default(),
        }
    }

    fn board(&self) -> PageBoard {
        let acts = Arc::clone(&self.acts);
        let given = PageGiven {
            time: Arc::new(|| Some(PARTY_MS)),
            texts: Arc::new(Told {
                messages: crowding_messages().into_iter().collect::<BTreeMap<_, _>>(),
                ..Told::default()
            }),
            touch: false,
            acts: Arc::new(move |action| {
                acts.lock().expect("no panic").push(action);
                true
            }),
        };
        PageBoard::among(given, &self.turns)
    }

    fn window(&self, boards: &[PageBoard]) -> Window {
        Window::new(&self.clock, boards)
    }
}

fn says(text: &str) -> Arc<Page> {
    Thing::stack("root")
        .holding([Thing::line("it", TextRole::Body, text)])
        .page()
}

/// That what was drawn is a third of all the time, and no less than there is
/// room for.
fn assert_a_third(window: &Window, begun: Instant, what: &str) {
    let all = now(&window.clock).duration_since(begun);
    let share = window.busy.as_secs_f64() / all.as_secs_f64();
    assert!((0.25..=0.35).contains(&share), "{what}: {share:.3}");
}

#[test]
fn whatever_changes_and_however_little_a_page_has_a_third_of_the_time() {
    type Made = fn(u32) -> Arc<Page>;
    let pages: [(&str, Made); 8] = [
        ("a new one before all", |round| new_first(round, 100)),
        ("another one before all", |round| another_first(round, 100)),
        ("another width", |round| other_width(round, 10)),
        ("texts crowded out", crowded_out),
        ("how pale it is", |round| {
            flickering(Flicker::Opacity, round, 100)
        }),
        ("what is off", |round| flickering(Flicker::Off, round, 100)),
        ("fills", |round| flickering(Flicker::Fill, round, 100)),
        ("colours of texts", |round| {
            flickering(Flicker::Ink, round, 100)
        }),
    ];
    for (what, page) in pages {
        let all = Pages::new();
        let board = all.board();
        let mut window = all.window(std::slice::from_ref(&board));
        board.show(&page(0));
        let begun = now(&all.clock);
        let mut rounds = 0;
        while now(&all.clock) < begun + Duration::from_secs(2) {
            rounds += 1;
            board.show(&page(rounds));
            window.goes_on(PAGES);
        }
        assert_a_third(&window, begun, what);
        // What came between two turns was one page.
        assert!(window.drawn.len() < rounds as usize, "{what}");
        // What was shown last is there in the end.
        window.goes_on(COST * 4);
        let shown = window.reads();
        let mut fresh = all.window(&[all.board()]);
        fresh.boards.get()[0].show(&page(rounds));
        fresh.goes_on(COST * 4);
        assert_eq!(shown, fresh.reads(), "{what}");
    }
}

#[test]
fn however_many_pages_there_are_they_share_it_and_none_is_left_out() {
    for count in [1, 2, 4] {
        let all = Pages::new();
        let boards: Vec<PageBoard> = (0..count).map(|_| all.board()).collect();
        let mut window = all.window(&boards);
        let quiet = &boards[count - 1];
        quiet.show(&says("quiet"));
        let begun = now(&all.clock);
        let mut round = 0;
        while now(&all.clock) < begun + Duration::from_secs(4) {
            round += 1;
            for (at, board) in boards.iter().enumerate() {
                if count == 1 || at < count - 1 {
                    board.show(&says(&format!("{at} says {round}")));
                }
            }
            window.goes_on(PAGES);
        }
        assert_a_third(&window, begun, &format!("{count} pages"));
        // One that wants something once waits for the others once.
        let asked = now(&all.clock);
        quiet.show(&says("heard"));
        while !window.reads().contains(&"heard".to_owned()) {
            for (at, board) in boards.iter().enumerate().take(count - 1) {
                round += 1;
                board.show(&says(&format!("{at} says {round}")));
            }
            window.frame();
            let waited = now(&all.clock).duration_since(asked);
            assert!(waited < COST * 4 * count as u32, "{count}: {waited:?}");
        }
    }
}

#[test]
fn a_page_in_a_window_that_draws_nothing_holds_up_no_other() {
    let all = Pages::new();
    let (hidden, seen) = (all.board(), all.board());
    let mut dark = all.window(std::slice::from_ref(&hidden));
    let mut window = all.window(std::slice::from_ref(&seen));
    dark.frame();
    window.frame();
    // It is before the other in the line, and never comes.
    hidden.show(&says("nobody sees it"));
    for round in 0..10 {
        let text = format!("round {round}");
        seen.show(&says(&text));
        window.goes_on(Duration::from_millis(300));
        assert_eq!(window.reads(), [text]);
    }
    // Once its window draws again, it has its turn.
    dark.goes_on(Duration::from_millis(300));
    assert_eq!(dark.reads(), ["nobody sees it"]);
}

#[test]
fn a_computer_that_sleeps_while_a_page_is_drawn_holds_up_nothing_for_long() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.window(std::slice::from_ref(&board));
    board.show(&says("before"));
    window.tree.pass_headless(&mut window.app);
    assert_eq!(window.reads(), ["before"]);
    window.sets_clock(Duration::from_secs(8 * 60 * 60));
    board.show(&says("after"));
    window.goes_on(Duration::from_millis(1_100));
    assert_eq!(window.reads(), ["after"]);
}

#[test]
fn a_page_that_is_closed_while_it_waits_or_is_drawn_leaves_its_turn() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.window(&boards);
    for frames in 0..8 {
        boards[0].show(&says("goes"));
        boards[1].show(&says("stays"));
        for _ in 0..frames {
            window.frame();
        }
        window.boards.set(vec![boards[1].clone()]);
        window.goes_on(Duration::from_millis(400));
        assert_eq!(window.reads(), ["stays"], "after {frames} frames");
        window.boards.set(boards.to_vec());
        window.goes_on(Duration::from_millis(400));
        assert_eq!(window.reads(), ["goes", "stays"]);
    }
}

#[test]
fn somebody_who_is_everywhere_and_speaks_is_drawn_a_few_at_a_time() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.window(std::slice::from_ref(&board));
    board.show(&one_member_everywhere());
    window.goes_on(Duration::from_secs(1));
    window.drawn.clear();
    window.busy = Duration::ZERO;
    let begun = now(&all.clock);
    for round in 0..60 {
        let speaking = (round % 2 == 0).then_some(1);
        board.set_speaking(speaking.into_iter().collect());
        window.goes_on(Duration::from_millis(50));
    }
    assert_a_third(&window, begun, "a member who speaks and speaks");
    assert!(window.drawn.iter().all(|drawn| *drawn <= 64));
    // And in the end each is as it should be.
    let rings = |window: &mut Window| {
        let ring = Tokens::for_light(LightId::default()).accent;
        let layout = window.tree.last_layout().expect("a pass was made");
        let quads = window.tree.resolve_quads(layout);
        let has_ring = |quad: &&lurq::layout::quad::Quad| {
            let border = quad.border.and_then(|border| border.top);
            border.is_some_and(|border| border.color == ring)
        };
        quads.iter().filter(has_ring).count()
    };
    window.goes_on(Duration::from_secs(5));
    assert_eq!(rings(&mut window), 0);
    board.set_speaking([1].into());
    window.goes_on(Duration::from_secs(5));
    // Only what is in its place is in the list of what is drawn.
    assert!(rings(&mut window) >= 10);
    let drawn: usize = window.drawn.iter().rev().take(32).sum();
    assert_eq!(drawn, 1_999, "each once for one change");
}

#[test]
fn what_is_read_and_pressed_goes_by_the_page_that_is_drawn() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.window(std::slice::from_ref(&board));
    let button = Thing::button("old", Weight::Normal, "Old");
    board.show(&Thing::stack("root").holding([button]).page());
    window.goes_on(Duration::from_millis(400));
    board.show(&says("new"));
    let left = lurq::app::events::MouseButton::Left;
    window.tree.mouse_move(10.0, 10.0);
    window.tree.mouse_down(10.0, 10.0, left);
    window.tree.mouse_up(10.0, 10.0, left);
    assert_eq!(*all.acts.lock().expect("no panic"), [pressed("old")]);
    assert_eq!(window.reads(), ["Old"]);
    window.goes_on(Duration::from_millis(400));
    assert_eq!(window.reads(), ["new"]);
}
