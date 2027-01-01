//! A view that is given another board shows that one alone, and nothing of the
//! one before is left behind.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::tree_for;
use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx, events::MouseButton},
    core::Signal,
    layout::quad::QuadContent,
    node::Element,
};
use parties_plugin_api::page::{Picture, TextRole, Weight};
use parties_ui::{
    components::plugin_page::{PageBoard, PageGiven, PageTurns, PluginPageView},
    fixtures::plugin_pages::{
        Thing, Told, cover,
        many::{crowd, crowded},
    },
    theme::{self, LightId, Tokens},
};

struct Room;

#[derive(Clone)]
struct RoomProps(Signal<PageBoard>);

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
        // The same view in the same place, whatever the board is.
        let board = ctx.props::<RoomProps>().0.get();
        ctx.mount::<PluginPageView>(board)
    }
}

/// A board, and what is let go of with it.
fn board(turns: &PageTurns) -> (PageBoard, Arc<()>) {
    let held = Arc::new(());
    let of_board = Arc::clone(&held);
    let given = PageGiven {
        time: Arc::new(|| None),
        texts: Arc::new(Told::default()),
        touch: false,
        acts: Arc::new(move |_| {
            let _ = &of_board;
            true
        }),
    };
    (PageBoard::among(given, turns), held)
}

fn image(key: &str, side: f32) -> Thing {
    let image = Thing::image(key, "cover.png").sized(side, side);
    Thing::column("root").holding([image, Thing::line("text", TextRole::Body, key)])
}

struct Window(App, Tree);

impl Window {
    fn pass(&mut self) {
        let now = Instant::now();
        for _ in 0..4 {
            self.1.pass_headless(&mut self.0);
            self.1.tick_timers_at(now);
        }
    }

    fn waits(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !is_so(self) {
            assert!(started.elapsed() < Duration::from_secs(60), "never: {what}");
            std::thread::sleep(Duration::from_millis(2));
            self.pass();
        }
    }

    fn pictures(&self) -> usize {
        let quads = self.1.painted_quads().into_iter();
        quads
            .filter(|quad| matches!(quad.content, QuadContent::Image { .. }))
            .count()
    }

    /// Writes at the end of the field, which is at the top.
    fn types(&mut self, text: &str) {
        self.1.mouse_move(200.0, 20.0);
        self.1.mouse_down(200.0, 20.0, MouseButton::Left);
        self.1.mouse_up(200.0, 20.0, MouseButton::Left);
        self.pass();
        // Two clicks in a row choose a word.
        let end = std::iter::once("End".to_owned());
        for letter in end.chain(text.chars().map(String::from)) {
            self.1.key_down(letter.clone(), letter, false, false, false);
            self.pass();
        }
    }

    fn written(&mut self) -> String {
        let field = self.1.get_element_by_id_mut("in page:it-field");
        let field = field.and_then(|field| field.as_text_input());
        field.expect("the field").value()
    }

    /// How far along its length the slider stands.
    fn stands(&mut self) -> f32 {
        let slider = self.1.get_element_by_id_mut("in page:it-slider");
        let slider = slider.and_then(|slider| slider.as_slider());
        slider.expect("the slider").value() / (1 << 20) as f32
    }

    fn reads(&self) -> Vec<String> {
        let nodes = common::audit::nodes(&self.1);
        nodes.into_iter().filter_map(|node| node.text).collect()
    }
}

fn window(slot: &Signal<PageBoard>) -> Window {
    let mut app = App::new();
    theme::install(&mut app);
    let mut tree = tree_for(&app, false);
    tree.resize(400, 300);
    tree.mount_root::<Room>(&mut app, RoomProps(slot.clone()));
    let mut window = Window(app, tree);
    window.pass();
    window
}

/// Two pages with a field of the same key: each keeps what was written in its own,
/// and what is written is told for the one that is shown.
#[test]
fn what_is_written_stays_with_its_page_and_comes_back_with_it() {
    let begun = Instant::now();
    let turns = PageTurns::by(move || begun);
    let (first, _held) = board(&turns);
    let (second, _held) = board(&turns);
    let page = |value| Thing::column("root").holding([Thing::field("it", "Search", value)]);
    first.show(&page("").page());
    second.show(&page("theirs").page());
    let slot = Signal::new(first.clone());
    let mut window = window(&slot);
    window.types("ab");
    assert_eq!(window.written(), "ab");
    slot.set(second.clone());
    window.pass();
    assert_eq!(window.written(), "theirs");
    // The echo of a letter is for the page it was written in.
    second.show(&page("ab").page());
    window.pass();
    assert_eq!(window.written(), "ab");
    second.show(&page("theirs").page());
    window.pass();
    window.types("c");
    assert_eq!(window.written(), "theirsc");
    slot.set(first.clone());
    window.pass();
    assert_eq!(window.written(), "ab");
}

/// The view goes while somebody drags and the keyboard is elsewhere: nobody lets go
/// of the slider then. What the page says is there nevertheless, whether it comes or
/// has been there all the time.
#[test]
fn a_slider_is_in_no_hand_once_its_view_went() {
    let clock = Arc::new(Mutex::new(Instant::now()));
    let goes_by = Arc::clone(&clock);
    let turns = PageTurns::by(move || *goes_by.lock().expect("no panic"));
    let (first, _held) = board(&turns);
    let (second, _held) = board(&turns);
    let page = |value| {
        let slider = Thing::slider("it", "How loud", value, [0.0, 100.0, 1.0]);
        let button = Thing::button("next", Weight::Normal, "Next");
        Thing::column("root").holding([slider, button])
    };
    first.show(&page(0.0).page());
    second.show(&Thing::column("root").page());
    let slot = Signal::new(first.clone());
    let mut window = window(&slot);
    let goes_in_a_drag = |window: &mut Window| {
        window.1.mouse_move(200.0, 10.0);
        window.1.mouse_down(200.0, 10.0, MouseButton::Left);
        window.pass();
        assert_eq!(window.stands(), 0.5);
        let tab = || "Tab".to_owned();
        window.1.key_down(tab(), tab(), false, false, false);
        window.pass();
        slot.set(second.clone());
        window.pass();
        window.1.mouse_up(200.0, 10.0, MouseButton::Left);
        window.pass();
    };
    goes_in_a_drag(&mut window);
    slot.set(first.clone());
    window.pass();
    first.show(&page(100.0).page());
    window.pass();
    assert_eq!(window.stands(), 1.0);
    goes_in_a_drag(&mut window);
    *clock.lock().expect("no panic") += Duration::from_secs(5);
    slot.set(first.clone());
    window.pass();
    assert_eq!(window.stands(), 1.0);
}

#[test]
fn a_page_that_is_closed_keeps_no_picture_of_a_member() {
    /// Two members, in the smallest of the sizes.
    const TWO: usize = 2 * 48 * 48 * 4;
    let begun = Instant::now();
    let turns = PageTurns::by(move || begun);
    let (first, _held) = board(&turns);
    let (second, _held) = board(&turns);
    first.set_people(crowd(2, 48));
    first.show(&crowded(2, &[20.0]));
    second.show(&image("two", 100.0).page());
    let slot = Signal::new(first.clone());
    let mut window = window(&slot);
    for decoded in [2, 4] {
        // That one is decoded counts as soon as it begins.
        window.waits("the pictures", |window| window.pictures() == 2);
        assert_eq!(first.faces_decoded(), decoded);
        // It counts for all that take turns with it.
        assert_eq!(second.face_bytes(), TWO);
        slot.set(second.clone());
        window.pass();
        assert_eq!(first.face_bytes(), 0);
        slot.set(first.clone());
        window.pass();
    }
}

#[test]
fn a_view_with_another_board_leaves_nothing_of_the_one_before() {
    let begun = Instant::now();
    let turns = PageTurns::by(move || begun);
    let (first, held_by_first) = board(&turns);
    let (second, _held) = board(&turns);
    first.show(&image("one", 60.0).page());
    second.show(&image("two", 100.0).page());
    let slot = Signal::new(first.clone());
    let mut window = window(&slot);
    assert_eq!(window.reads(), ["one"]);
    let picture = Picture::Packed("cover.png".to_owned());
    let file = cover(200, [1, 2, 3], [1, 2, 3]);
    first.set_picture(&picture, Some(file.clone()));
    let bytes = |side: usize| side * side * 4;
    window.waits("the first", |_| first.picture_bytes() == bytes(60));

    slot.set(second.clone());
    window.pass();
    assert_eq!(window.reads(), ["two"]);
    // Nobody has the first any more, so all of it goes.
    drop(first);
    window.waits("the end of it", |_| Arc::strong_count(&held_by_first) == 1);

    // What the second one shows no more is let go of there as well.
    second.set_picture(&picture, Some(file));
    window.waits("the second", |_| second.picture_bytes() == bytes(100));
    second.show(&image("three", 10.0).page());
    window.pass();
    window.waits("the small one", |_| second.picture_bytes() == bytes(10));
    assert_eq!(window.reads(), ["three"]);
}
