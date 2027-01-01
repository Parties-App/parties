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
    scene::Drawn,
    tree_for,
};
use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx},
    components::{Column, Stack},
    core::Signal,
    layout::quad::QuadContent,
    node::Element,
};
use parties_plugin_api::page::{Action, Curve, Motion, Page, TextRole, Weight};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{
        PARTY_MS, Thing, Told,
        hostile::{
            Flicker, another_first, crowded_out, crowding_messages, flickering, new_first,
            one_member_everywhere, other_width,
        },
        moving::swarm,
    },
    theme::{self, LightId, Tokens},
};

/// What a pass costs in which something of a page is drawn.
const COST: Duration = Duration::from_millis(40);
/// What a pass costs in which something only goes on with its way.
const COST_OF_MOVING: Duration = Duration::from_millis(3);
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
    /// What a pass costs in which no node is drawn and something blends or moves.
    cost_between: Duration,
}

impl Window {
    fn new(clock: &Clock, boards: &[PageBoard], moving: bool) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = tree_for(&app, moving);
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
            cost_between: if moving { COST_OF_MOVING } else { COST },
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
        let cost = match (drawn > 0, is_blending) {
            (true, _) => COST,
            (false, true) => self.cost_between,
            (false, false) => Duration::ZERO,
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
        Window::new(&self.clock, boards, false)
    }

    /// One whose scenes move.
    fn lively_window(&self, boards: &[PageBoard]) -> Window {
        Window::new(&self.clock, boards, true)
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

/// So many things on one side of a scene or on the other, `ms` apart, and so many
/// nodes beside it.
fn crowd(count: usize, beside: usize, ms: u16, is_there: bool) -> Arc<Page> {
    let things = (0..count).map(|at| {
        let card = Thing::stack(format!("card {at}")).sized(4.0, 4.0);
        let card = card.painted(CARD).goes(Motion {
            ms,
            delay_ms: 0,
            curve: Curve::Linear,
        });
        card.at(if is_there { 390.0 } else { 10.0 }, 100.0)
    });
    let scene = Thing::scene("scene", 400.0, 200.0).filling().reaching();
    let beside = (0..beside).map(|at| Thing::row(format!("row {at}")));
    let all = [
        scene.holding(things),
        Thing::column("beside").holding(beside),
    ];
    Thing::stack("root")
        .filling()
        .reaching()
        .holding(all)
        .page()
}

const CARD: [u8; 3] = [1, 2, 3];

impl Window {
    /// How many things are between the two sides, on the pages one below the other.
    fn on_their_way(&self) -> Vec<usize> {
        let layout = self.tree.last_layout().expect("a pass was made");
        let quads = self.tree.resolve_quads(layout);
        let mut all = vec![0; self.boards.get().len()];
        for quad in &quads {
            let QuadContent::Rect { color, .. } = quad.content else {
                continue;
            };
            let drawn = Drawn::of(quad);
            if [color.r(), color.g(), color.b()] == CARD && (20.0..380.0).contains(&drawn.x) {
                all[(drawn.y / 200.0) as usize] += 1;
            }
        }
        all
    }
}

#[test]
fn what_moves_in_all_pages_together_has_a_bound() {
    let all = Pages::new();
    let boards = [all.board(), all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    let shows = |window: &mut Window, beside: usize, is_there: bool| {
        for board in &boards {
            board.show(&crowd(250, beside, 10_000, is_there));
        }
        window.goes_on(Duration::from_secs(3));
    };
    shows(&mut window, 0, false);
    shows(&mut window, 0, true);
    let mut moving = window.on_their_way();
    moving.sort_unstable();
    assert_eq!(moving, [12, 250, 250]);
    // With the page that is closed its room goes, and a page nobody sees has none.
    window.goes_on(Duration::from_secs(12));
    window.boards.set(boards[1..].to_vec());
    window.goes_on(Duration::from_secs(1));
    shows(&mut window, 0, false);
    assert_eq!(window.on_their_way(), [250, 250]);
}

#[test]
fn nothing_sets_off_beside_more_than_the_window_can_draw_in_every_picture() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    let long = Duration::from_secs(3);
    for (board, beside) in boards.iter().zip([1_700, 1_500]) {
        board.show(&crowd(50, beside, 10_000, false));
    }
    window.goes_on(long);
    for (board, beside) in boards.iter().zip([1_700, 1_500]) {
        board.show(&crowd(50, beside, 10_000, true));
    }
    window.goes_on(long);
    assert_eq!(window.on_their_way(), [0, 0]);
    // What nobody sees is not drawn in every picture.
    boards[1].set_seen(false);
    boards[0].show(&crowd(50, 1_700, 10_000, false));
    window.goes_on(long);
    assert_eq!(window.on_their_way(), [50, 0]);
}

#[test]
fn the_pictures_in_which_something_moves_count_as_well() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.lively_window(std::slice::from_ref(&board));
    board.show(&swarm(100, 0));
    window.goes_on(Duration::from_secs(1));
    window.busy = Duration::ZERO;
    let begun = now(&all.clock);
    let mut round = 0;
    while now(&all.clock) < begun + Duration::from_secs(4) {
        round += 1;
        board.show(&swarm(100, round));
        window.goes_on(PAGES);
    }
    let share = window.busy.as_secs_f64() / now(&all.clock).duration_since(begun).as_secs_f64();
    assert!((0.25..0.40).contains(&share), "{share:.3}");
}

#[test]
fn what_moves_for_long_holds_up_no_page() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    boards[0].show(&crowd(200, 0, 60_000, false));
    window.goes_on(Duration::from_secs(1));
    boards[0].show(&crowd(200, 0, 60_000, true));
    window.goes_on(Duration::from_secs(5));
    let asked = now(&all.clock);
    boards[1].show(&says("heard"));
    while !window.reads().contains(&"heard".to_owned()) {
        window.frame();
        let waited = now(&all.clock).duration_since(asked);
        assert!(waited < Duration::from_millis(700), "{waited:?}");
    }
}

#[test]
fn a_page_that_is_shown_in_another_view_has_everything_in_its_place() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.lively_window(std::slice::from_ref(&board));
    let page = |is_there: bool| {
        let card = Thing::stack("card").sized(4.0, 4.0).painted(CARD);
        let way = Motion {
            ms: 10_000,
            delay_ms: 0,
            curve: Curve::Linear,
        };
        let card = card.at(390.0, 100.0).goes(way).from((10.0, 100.0), 1.0);
        let scene = Thing::scene("scene", 400.0, 200.0).filling().reaching();
        scene.holding(is_there.then_some(card)).page()
    };
    board.show(&page(false));
    window.goes_on(Duration::from_secs(1));
    board.show(&page(true));
    window.goes_on(Duration::from_secs(3));
    assert_eq!(window.on_their_way(), [1]);
    let anew = |window: &mut Window, page: Option<Arc<Page>>| {
        window.boards.set(Vec::new());
        window.goes_on(Duration::from_secs(1));
        if let Some(page) = page {
            board.show(&page);
        }
        window.boards.set(vec![board.clone()]);
        window.goes_on(Duration::from_secs(1));
        assert_eq!(window.on_their_way(), [0]);
    };
    anew(&mut window, None);
    // And what came while there was no view comes from nowhere.
    board.show(&page(false));
    window.goes_on(Duration::from_secs(1));
    anew(&mut window, Some(page(true)));
}
