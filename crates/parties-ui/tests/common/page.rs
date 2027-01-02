//! The harness of a plugin's page: the page alone in a tree without a window,
//! with a party whose time stands still until a test moves it.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use lurq::{
    app::{
        App, Tree,
        component::Component,
        ctx::Ctx,
        events::{KeyboardEvent, MouseButton, MouseEvent},
        profiler::{Phase, ProfilingHandle, RecordingOptions, SampleData},
    },
    components::{Column, Rect, Row, Stack},
    layout::quad::{Quad, QuadContent},
    node::{color::Color, dimension::Dimension},
};
use lurq::{core::Signal, node::Element};
use parties_plugin_api::page::{Action, Page, Picture};
use parties_proto::bytes::Bytes;
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{PARTY_MS, Thing, Told},
    theme::{self, LightId, Tokens, TypeScale, motion::Motion},
};

use super::{audit, tree_for};

/// How long a test waits for a picture that has to come: the machine may be
/// busy. One that comes ends the wait at once.
pub const AT_MOST: Duration = Duration::from_secs(60);

/// When the time of every harness begins. A timer that is started outside a window goes by
/// the clock of the one that was drawn last: with a later one the timers of a harness
/// beside it would wait for ever.
static BEGUN: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The window around the page: it gives it the light.
struct Room;

#[derive(Clone)]
struct RoomProps {
    board: PageBoard,
    behind: Arc<AtomicU64>,
    keys_behind: Arc<Mutex<Vec<String>>>,
    light: Signal<LightId>,
    still: Signal<bool>,
    place: Option<[f32; 4]>,
}

/// It is mounted once.
impl PartialEq for RoomProps {
    fn eq(&self, other: &Self) -> bool {
        self.board == other.board
    }
}

impl Component for Room {
    type Props = RoomProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let RoomProps {
            board,
            behind,
            keys_behind,
            light,
            still,
            place,
        } = ctx.props::<RoomProps>().clone();
        let motion = if still.get() {
            Motion::Reduced
        } else {
            Motion::Full
        };
        ctx.provide_if_changed(Tokens::for_light(light.get()).with_motion(motion));
        let page = ctx.mount::<PluginPageView>(board);
        let page = match place {
            None => page,
            Some([left, top, width, height]) => Column::new()
                .child(Rect::new(width, top))
                .child(
                    Row::new()
                        .child(Rect::new(left, height))
                        .child(Stack::new().size(width, height).child(page)),
                )
                .into(),
        };
        Stack::new()
            .width(Dimension::Pct(100.0))
            .height(Dimension::Pct(100.0))
            .on_click(move |_: MouseEvent| {
                behind.fetch_add(1, Ordering::Relaxed);
            })
            .on_key_down(move |event: KeyboardEvent| {
                let mut keys = keys_behind.lock().expect("no panic");
                keys.push(event.key.clone());
            })
            .child(page)
    }
}

/// Whether what a person did was taken.
type Hears = Box<dyn Fn(Action) -> bool + Send>;

pub struct PageHarness {
    pub app: App,
    pub tree: Tree,
    pub board: PageBoard,
    pub page: Arc<Page>,
    /// What the person did, in its order.
    pub acts: Arc<Mutex<Vec<Action>>>,
    hears: Arc<Mutex<Hears>>,
    pub texts: Arc<Told>,
    pub light: Signal<LightId>,
    /// The person wants less motion.
    pub still: Signal<bool>,
    /// How many presses reached what the page lies on.
    pub behind: Arc<AtomicU64>,
    /// The keys that did.
    pub keys_behind: Arc<Mutex<Vec<String>>>,
    party_ms: Arc<AtomicU64>,
    /// Of the timers of the window and of the turns of its pages.
    clock: Arc<Mutex<Instant>>,
}

/// How the harness begins.
pub struct Begins {
    pub size: (u32, u32),
    pub touch: bool,
    pub messages: Vec<(String, String)>,
    /// Where the page is in the window, and how large: all of it if this says
    /// nothing.
    pub place: Option<[f32; 4]>,
    /// What moves does, by the clock of the test.
    pub moving: bool,
}

impl Default for Begins {
    fn default() -> Self {
        Self {
            size: (800, 600),
            touch: false,
            messages: Vec::new(),
            place: None,
            moving: false,
        }
    }
}

impl PageHarness {
    pub fn new(root: Thing) -> Self {
        Self::with(root, Begins::default())
    }

    pub fn with(root: Thing, begins: Begins) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        if begins.touch {
            theme::typography::install(&mut app, TypeScale::Phone);
        }
        let mut tree = tree_for(&app, begins.moving);
        let begun = *BEGUN;
        tree.set_timer_clock(Some(begun));
        tree.set_animation_clock(Some(begun));
        let clock = Arc::new(Mutex::new(begun));
        tree.resize(begins.size.0, begins.size.1);
        let party_ms = Arc::new(AtomicU64::new(PARTY_MS));
        let acts: Arc<Mutex<Vec<Action>>> = Arc::default();
        let texts = Arc::new(Told {
            messages: begins.messages.into_iter().collect::<BTreeMap<_, _>>(),
            ..Told::default()
        });
        let (time, heard) = (Arc::clone(&party_ms), Arc::clone(&acts));
        let hears: Arc<Mutex<Hears>> = Arc::new(Mutex::new(Box::new(|_| true)));
        let answers = Arc::clone(&hears);
        let goes_by = Arc::clone(&clock);
        let turns = PageTurns::by(move || *goes_by.lock().expect("no panic"));
        let given = PageGiven {
            // 0 stands for a time that is not known.
            time: Arc::new(move || Some(time.load(Ordering::Relaxed)).filter(|now| *now > 0)),
            texts: Arc::clone(&texts) as _,
            touch: begins.touch,
            acts: Arc::new(move |action| {
                heard.lock().expect("no panic").push(action.clone());
                answers.lock().expect("no panic")(action)
            }),
        };
        let board = PageBoard::among(given, &turns);
        let light = Signal::new(LightId::default());
        let still = Signal::new(false);
        let behind = Arc::new(AtomicU64::new(0));
        let keys_behind: Arc<Mutex<Vec<String>>> = Arc::default();
        let props = RoomProps {
            board: board.clone(),
            behind: Arc::clone(&behind),
            keys_behind: Arc::clone(&keys_behind),
            light: light.clone(),
            still: still.clone(),
            place: begins.place,
        };
        tree.mount_root::<Room>(&mut app, props);
        let mut harness = Self {
            app,
            tree,
            board,
            page: Arc::default(),
            acts,
            hears,
            texts,
            light,
            still,
            behind,
            keys_behind,
            party_ms,
            clock,
        };
        harness.show(root);
        harness
    }

    /// From now on this says whether what the person does is taken. Without it all
    /// of it is.
    pub fn heard_by(&self, hears: impl Fn(Action) -> bool + Send + 'static) {
        *self.hears.lock().expect("no panic") = Box::new(hears);
    }

    /// The page that follows, and what the window draws of it.
    pub fn show(&mut self, root: Thing) {
        self.show_page(root.page());
    }

    pub fn show_page(&mut self, page: Arc<Page>) {
        self.take(page);
        self.pass();
    }

    /// The page that follows, before the window draws anything of it.
    pub fn put(&mut self, root: Thing) {
        self.take(root.page());
    }

    fn take(&mut self, page: Arc<Page>) {
        self.board.show(&page);
        self.page = page;
    }

    /// Draws until nothing asks for more: what is measured is drawn once more
    /// after that, and the page has a turn for each.
    pub fn pass(&mut self) {
        let clock = self.clock();
        for _ in 0..4 {
            self.tree.pass_headless(&mut self.app);
            self.tree.tick_timers_at(clock);
        }
    }

    pub fn clock(&self) -> Instant {
        *self.clock.lock().expect("no panic")
    }

    pub fn set_time(&self, party_ms: u64) {
        self.party_ms.store(party_ms, Ordering::Relaxed);
    }

    /// Lets time go by, for the party and for the timers of the window.
    pub fn advance(&mut self, millis: u64) {
        self.party_ms.fetch_add(millis, Ordering::Relaxed);
        self.advance_window(millis);
    }

    /// The same for the timers alone.
    pub fn advance_window(&mut self, millis: u64) {
        let clock = self.clock() + Duration::from_millis(millis);
        *self.clock.lock().expect("no panic") = clock;
        self.tree.set_timer_clock(Some(clock));
        self.tree.set_animation_clock(Some(clock));
        self.tree.tick_timers_at(clock);
        self.pass();
    }

    pub fn bounds(&mut self, key: &str) -> [f32; 4] {
        let element = self.tree.get_element_by_id_mut(&format!("page:{key}"));
        let bounds = element.unwrap_or_else(|| panic!("no node {key}")).bounds();
        let bounds = bounds.unwrap_or_else(|| panic!("{key} is not laid out"));
        [bounds.x, bounds.y, bounds.width, bounds.height]
    }

    pub fn exists(&mut self, key: &str) -> bool {
        self.tree
            .get_element_by_id(&format!("page:{key}"))
            .is_some()
    }

    /// What the window knows the node by, to tell whether it is the same one.
    pub fn node(&mut self, key: &str) -> lurq::core::NodeId {
        let element = self.tree.get_element_by_id(&format!("page:{key}"));
        element.unwrap_or_else(|| panic!("no node {key}")).node_id()
    }

    pub fn quads(&mut self) -> Vec<Quad> {
        let layout = self.tree.last_layout().expect("a pass was made");
        self.tree.resolve_quads(layout)
    }

    /// How often a node of the page is drawn anew while `act` goes on. All
    /// that a timer has drawn at once count as one.
    pub fn drawn(&mut self, act: impl FnOnce(&mut Self)) -> usize {
        let profiling = self.tree.profiling_handle();
        nodes_drawn(&profiling, || act(self))
    }

    /// Everything that is drawn anew in the passes of `act`.
    pub fn renders(&mut self, act: impl FnOnce(&mut Self)) -> Vec<Render> {
        let profiling = self.tree.profiling_handle();
        renders(&profiling, || act(self))
    }

    /// All that is drawn in exactly the place of the node: what is behind it
    /// and around it, and itself.
    pub fn look(&mut self, key: &str) -> Vec<Quad> {
        let bounds = self.bounds(key);
        let is_it = |quad: &Quad| {
            let at = [quad.x, quad.y, quad.width, quad.height];
            at.into_iter()
                .zip(bounds)
                .all(|(one, other)| (one - other).abs() < 0.01)
        };
        self.quads().into_iter().filter(is_it).collect()
    }

    /// The even colour behind the node.
    pub fn fill(&mut self, key: &str) -> Option<Color> {
        self.look(key).iter().find_map(|quad| match quad.content {
            QuadContent::Rect { color, .. } => Some(color),
            _ => None,
        })
    }

    /// Everything there is to read, in the order of the page.
    pub fn read(&self) -> Vec<String> {
        let nodes = audit::nodes(&self.tree);
        nodes.into_iter().filter_map(|node| node.text).collect()
    }

    /// The text of a node, or of the first thing in it that has one.
    pub fn text(&mut self, key: &str) -> String {
        let element = self.tree.get_element_by_id(&format!("page:{key}"));
        let element = element.unwrap_or_else(|| panic!("no node {key}"));
        let own = element.text_content().map(str::to_owned);
        own.or_else(|| first_text(element)).unwrap_or_default()
    }

    /// What is said of it to whoever does not see it. The toolkit keeps that only
    /// for its tools.
    #[cfg(feature = "mcp")]
    pub fn said(&mut self, key: &str, what: &str) -> Option<String> {
        let element = self.tree.get_element_by_id_mut(&format!("page:{key}"))?;
        element.description(what)
    }

    pub fn middle(&mut self, key: &str) -> (f32, f32) {
        let [x, y, width, height] = self.bounds(key);
        (x + width / 2.0, y + height / 2.0)
    }

    pub fn move_to(&mut self, key: &str) {
        let (x, y) = self.middle(key);
        self.tree.mouse_move(x, y);
        self.pass();
    }

    pub fn press(&mut self, key: &str) {
        let (x, y) = self.middle(key);
        self.tree.mouse_move(x, y);
        self.tree.mouse_down(x, y, MouseButton::Left);
        self.pass();
    }

    pub fn let_go(&mut self, (x, y): (f32, f32)) {
        self.tree.mouse_up(x, y, MouseButton::Left);
        self.pass();
    }

    pub fn click(&mut self, key: &str) {
        self.press(key);
        let at = self.middle(key);
        self.let_go(at);
    }

    pub fn key(&mut self, key: &str) {
        let code = if key == " " { "Space" } else { key }.to_owned();
        self.tree
            .key_down(key.to_owned(), code.clone(), false, false, false);
        self.tree.key_up(key.to_owned(), code, false, false, false);
        self.pass();
    }

    /// The key of the node that has the keyboard.
    pub fn focused(&mut self) -> Option<String> {
        let focused = self.tree.focused_element()?.node_id();
        let page = Arc::clone(&self.page);
        // What lies in another one comes after it.
        page.nodes()
            .iter()
            .rev()
            .map(|node| &node.key)
            .find_map(|key| {
                let element = self.tree.get_element_by_id(&format!("page:{key}"))?;
                holds(element, focused).then(|| key.clone())
            })
    }

    pub fn acted(&self) -> Vec<Action> {
        std::mem::take(&mut *self.acts.lock().expect("no panic"))
    }
}

/// Gives the page the file of one of its pictures.
pub fn give(harness: &mut PageHarness, picture: &Picture, file: Bytes) {
    harness.board.set_picture(picture, Some(file));
    harness.pass();
}

/// Draws until something is so that another thread has to do first.
pub fn wait_for(harness: &mut PageHarness, what: &str, is_so: impl Fn(&mut PageHarness) -> bool) {
    let started = Instant::now();
    while !is_so(harness) {
        assert!(started.elapsed() < AT_MOST, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
        harness.pass();
    }
}

/// How often nodes of pages are drawn while `act` goes on in the window with
/// this profiling.
pub fn nodes_drawn(profiling: &ProfilingHandle, act: impl FnOnce()) -> usize {
    let options = RecordingOptions {
        detailed: true,
        ..RecordingOptions::default()
    };
    let started = profiling.start_recording(options).expect("none runs");
    act();
    let report = profiling.end(started.id).expect("it runs");
    let is_node = |name: &str| name.ends_with("NodeView");
    let of_a_timer = report.samples.iter().filter(|sample| match &sample.data {
        SampleData::UiUpdate(update) => {
            update.frame_id.is_none() && update.causes.iter().any(|cause| is_node(cause.component))
        }
        _ => false,
    });
    let spans = report.samples.iter().flat_map(|sample| match &sample.data {
        SampleData::Pass(pass) => {
            assert_eq!(pass.dropped_spans, 0);
            &pass.spans[..]
        }
        _ => &[],
    });
    let drawn = spans.filter(|span| span.phase == Phase::Rebuild);
    let in_a_pass = drawn.filter(|span| span.component.is_some_and(is_node));
    in_a_pass.count() + of_a_timer.count()
}

/// That a component was drawn anew.
#[derive(Debug)]
pub struct Render {
    pub component: &'static str,
    /// It was not drawn because what it lies in was, but put in its place alone.
    pub is_by_itself: bool,
}

pub fn renders(profiling: &ProfilingHandle, act: impl FnOnce()) -> Vec<Render> {
    let options = RecordingOptions {
        detailed: true,
        ..RecordingOptions::default()
    };
    let started = profiling.start_recording(options).expect("none runs");
    act();
    let report = profiling.end(started.id).expect("it runs");
    let mut renders = Vec::new();
    for sample in &report.samples {
        let SampleData::Pass(pass) = &sample.data else {
            continue;
        };
        assert_eq!(pass.dropped_spans, 0);
        // They come by when they began.
        let mut is_over_at = 0;
        for span in pass
            .spans
            .iter()
            .filter(|span| span.phase == Phase::Rebuild)
        {
            let Some(component) = span.component else {
                continue;
            };
            let is_by_itself = span.start_ns >= is_over_at;
            if is_by_itself {
                is_over_at = span.end_ns;
            }
            renders.push(Render {
                component,
                is_by_itself,
            });
        }
    }
    renders
}

fn holds(element: lurq::node::ElementRef<'_>, node: lurq::core::NodeId) -> bool {
    let children = element.children();
    element.node_id() == node || children.iter().any(|child| holds(child, node))
}

fn first_text(element: lurq::node::ElementRef<'_>) -> Option<String> {
    let children = element.children();
    children.iter().find_map(|child| {
        let own = child.text_content().map(str::to_owned);
        own.or_else(|| first_text(child))
    })
}

pub fn pressed(key: &str) -> Action {
    Action::Pressed(key.to_owned())
}
