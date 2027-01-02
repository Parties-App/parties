//! Pages that take turns with each other in one window, by a clock of the test: a pass
//! in which something of a page is drawn takes as long as the test says.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx},
    components::{Column, Stack},
    core::Signal,
    node::Element,
};
use parties_plugin_api::page::Action;
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{PARTY_MS, Told, hostile::crowding_messages},
    theme::{self, LightId, Tokens},
};

use super::{page::nodes_drawn, tree_for};

/// What a pass costs in which something of a page is drawn.
pub const COST: Duration = Duration::from_millis(40);
/// What a pass costs in which something only goes on with its way.
pub const COST_OF_MOVING: Duration = Duration::from_millis(3);
/// Between two frames of the window.
pub const FRAME: Duration = Duration::from_millis(4);
pub type Clock = Arc<Mutex<Instant>>;

pub fn now(clock: &Clock) -> Instant {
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

pub struct Window {
    pub app: App,
    pub tree: Tree,
    pub clock: Clock,
    pub boards: Signal<Vec<PageBoard>>,
    /// How long it drew pages.
    pub busy: Duration,
    /// How many nodes it drew in each pass that drew any.
    pub drawn: Vec<usize>,
    /// What a pass costs in which no node is drawn and something blends or moves.
    cost_between: Duration,
}

impl Window {
    pub fn new(clock: &Clock, boards: &[PageBoard], moving: bool) -> Self {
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

    pub fn sets_clock(&mut self, by: Duration) {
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
    pub fn frame(&mut self) {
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

    pub fn goes_on(&mut self, long: Duration) {
        let until = now(&self.clock) + long;
        while now(&self.clock) < until {
            self.frame();
        }
    }

    pub fn reads(&self) -> Vec<String> {
        let nodes = super::audit::nodes(&self.tree);
        nodes.into_iter().filter_map(|node| node.text).collect()
    }
}

/// Pages that share the thread of a window by this clock.
pub struct Pages {
    pub clock: Clock,
    turns: PageTurns,
    pub acts: Arc<Mutex<Vec<Action>>>,
}

impl Pages {
    pub fn new() -> Self {
        let clock: Clock = Arc::new(Mutex::new(Instant::now()));
        let goes_by = Arc::clone(&clock);
        Self {
            clock,
            turns: PageTurns::by(move || now(&goes_by)),
            acts: Arc::default(),
        }
    }

    pub fn board(&self) -> PageBoard {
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

    pub fn window(&self, boards: &[PageBoard]) -> Window {
        Window::new(&self.clock, boards, false)
    }

    /// One whose scenes move.
    pub fn lively_window(&self, boards: &[PageBoard]) -> Window {
        Window::new(&self.clock, boards, true)
    }
}
