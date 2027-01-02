//! Nothing of a page is drawn into a picture of its own first. Each of these
//! layers has a texture as large as what it holds, up to the whole window, and a
//! page can have two thousand nodes: a card has no room for that. Only what is faded in
//! a scene has one, and what these take together is counted and has a bound.
//!
//! A window that nobody sees draws pages for a card that is played.

#![cfg(windows)]

mod common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::page::{Begins, PageHarness};
use lurq::{
    app::render_engine::RenderEngine,
    layout::render_list::RenderList,
    raw_window_handle::{DisplayHandle, WindowHandle},
};
use parties_plugin_api::{
    limits::MAX_PAGE_NODES,
    page::{
        Color, Element, Picture, Progress, ProgressValue, Shadow, Shape, TextRole, ThemeColor,
        Weight,
    },
};
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::{Thing, button, cover, plain},
    model::{Avatar, Picture as Face},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    platform::windows::EventLoopBuilderExtWindows,
    window::{Window, WindowId},
};

/// What the last frame was, and the most layers of any.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Drawn {
    frames: u32,
    rects: usize,
    images: usize,
    layers: usize,
    /// What their textures take, and what the client counted for them.
    layer_bytes: usize,
    counted: usize,
}

const SMALL: (u32, u32) = (1_108, 708);
/// As large as a window gets on most screens there are.
const LARGE: (u32, u32) = (3_840, 2_160);
const MIB: usize = 1024 * 1024;

struct Card(Arc<Mutex<Drawn>>);

impl RenderEngine for Card {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn render(&mut self, list: &RenderList, _: WindowHandle<'_>, _: DisplayHandle<'_>) -> bool {
        let mut drawn = self.0.lock().expect("no panic");
        drawn.frames += 1;
        drawn.rects = list.rects.len();
        drawn.images = list.images.len();
        drawn.layers = drawn.layers.max(list.layers.len());
        // A texture has so many pixels along its sides and the multiples of it.
        let textures = list.layers.iter().map(|layer| {
            let [width, height] = layer.painted().1.map(|side| side.next_multiple_of(64));
            width as usize * height as usize * 4
        });
        drawn.layer_bytes = drawn.layer_bytes.max(textures.sum());
        true
    }
}

/// What is drawn of `page` once it has so many pictures: `act` is what is done
/// on it before.
fn drawn(
    (window, size): (&Window, (u32, u32)),
    page: Thing,
    images: usize,
    act: impl FnOnce(&mut PageHarness),
) -> Drawn {
    let begins = Begins {
        size,
        ..Begins::default()
    };
    let mut harness = PageHarness::with(page, begins);
    act(&mut harness);
    let seen = Arc::new(Mutex::new(Drawn::default()));
    let of_card = Arc::clone(&seen);
    harness
        .tree
        .set_render_engine_factory(move || Box::new(Card(Arc::clone(&of_card))));
    let started = Instant::now();
    loop {
        harness.tree.request_redraw();
        harness.tree.pass(&mut harness.app, window);
        let mut seen = *seen.lock().expect("no panic");
        seen.counted = harness.board.layer_bytes();
        if seen.frames >= 20 && seen.images >= images {
            return seen;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{seen:?}");
        // What comes and goes does so, half of it seen.
        harness.advance(20);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn whole(thing: Thing) -> Thing {
    thing.filling().reaching()
}

fn pile(things: impl IntoIterator<Item = Thing>) -> Thing {
    whole(Thing::stack("root")).holding(things)
}

fn faded(thing: Thing) -> Thing {
    thing.styled(|style| style.opacity = 0.5)
}

/// With everything that is drawn beside what is in it.
fn dressed(thing: Thing) -> Thing {
    above(thing, Shadow::Large)
}

fn above(thing: Thing, shadow: Shadow) -> Thing {
    thing.filled(ThemeColor::Raised).styled(|style| {
        style.border = Some(Color::Theme(ThemeColor::Line));
        style.radius = 6.0;
        style.shadow = Some(shadow);
    })
}

/// One of everything a page has, each faded in something faded.
fn one_of_each() -> Thing {
    let mut face = button(Weight::Normal, "Ace of spades");
    face.face = Some(Picture::Packed("card.png".to_owned()));
    let bar = |shape| Progress {
        label: plain("How far it is"),
        shape,
        value: ProgressValue::Fixed(0.5),
    };
    let things = [
        Thing::line("words", TextRole::Body, "words"),
        Thing::icon("sign", "clock"),
        Thing::image("image", "card.png").sized(40.0, 40.0),
        Thing::image("not there yet", "none.png").sized(40.0, 40.0),
        Thing::pressed("face", face).sized(40.0, 60.0),
        Thing::avatar("letters", 1, 40.0),
        Thing::avatar("a face", 2, 40.0),
        Thing::progress("bar", bar(Shape::Bar)).wide(80.0),
        Thing::link("link", TextRole::Body, "link", "https://example.org/"),
        Thing::sign("cross", "close", "Remove"),
        Thing::button("primary", Weight::Primary, "Call"),
        Thing::button("danger", Weight::Danger, "Fold"),
        Thing::new("line", Element::Divider),
    ];
    let things = things.map(|thing| faded(dressed(thing)));
    pile([faded(dressed(Thing::column("all"))).holding(things)])
}

fn no_page_has_a_layer(window: &Window) {
    let many = MAX_PAGE_NODES - 1;
    let normal = |at: usize| whole(Thing::button(format!("{at}"), Weight::Normal, "x"));
    let off = |at| {
        normal(at).changed(|element| {
            if let Element::Button(button) = element {
                button.enabled = false;
            }
        })
    };
    let nothing = |_: &mut PageHarness| {};
    let pages = [
        ("buttons that are off", pile((0..many).map(off))),
        ("faded buttons", pile((0..many).map(|at| faded(normal(at))))),
    ];
    for (what, page) in pages {
        let drawn = drawn((window, SMALL), page, 0, nothing);
        assert!(drawn.rects >= many, "{what}: {drawn:?}");
        assert_eq!(drawn.layers, 0, "{what}: {drawn:?}");
    }

    let one_of_each = drawn((window, SMALL), one_of_each(), 6, |harness| {
        let person = |user_id, avatar| PagePerson {
            user_id,
            name: "Nora".to_owned(),
            avatar,
        };
        let picture = cover(40, [200, 2, 3], [1, 200, 3]);
        let face = Avatar::monogram("Nora").with_picture(Some(Face::from_bytes(picture.to_vec())));
        harness
            .board
            .set_people([person(1, Avatar::monogram("Mika")), person(2, face)]);
        harness.board.set_speaking([1, 2].into());
        let picture = Picture::Packed("card.png".to_owned());
        let file = cover(40, [1, 2, 3], [1, 2, 3]);
        harness.board.set_picture(&picture, Some(file));
        // The hint of the cross, and the line under the link.
        harness.move_to("cross");
        harness.advance(1_000);
    });
    assert!(one_of_each.rects > 40, "{one_of_each:?}");
    assert_eq!(one_of_each.layers, 0, "{one_of_each:?}");
}

/// These in a scene of 848 by 576, each somewhere else.
fn in_a_scene(things: impl IntoIterator<Item = Thing>) -> Thing {
    let things = things.into_iter().enumerate().map(|(at, thing)| {
        let at = at as f32;
        thing.at(100.0 + at * 12.0 % 640.0, 90.0 + at * 47.0 % 390.0)
    });
    whole(Thing::scene("scene", 848.0, 576.0)).holding(things)
}

fn what_is_faded_in_a_scene_is_counted_and_has_a_bound(window: &Window) {
    let window = (window, LARGE);
    let words = |key: String| Thing::line(key, TextRole::Label, "Somebody");
    let seat = |at| {
        let seat = Thing::column(format!("seat {at}")).sized(116.0, 124.0);
        faded(above(seat, Shadow::Small)).holding([words(format!("name {at}"))])
    };
    let card = |at| {
        let card = above(Thing::stack(format!("card {at}")), Shadow::Small);
        let card = faded(card).sized(78.0, 109.0);
        let card = card.holding([words(format!("value {at}"))]);
        card.placed(|place| place.degrees = at as f32 * 7.0)
    };
    let nothing = |_: &mut PageHarness| {};
    let table = (0..9).map(seat).chain((0..52).map(card));
    let table = drawn(window, in_a_scene(table), 0, nothing);
    assert_eq!(table.layers, 9 + 52, "{table:?}");
    assert!(table.layer_bytes <= table.counted, "{table:?}");
    assert!(table.counted < 128 * MIB, "{table:?}");

    // Each as large as the scene, and with something in it that leaves it.
    let huge = |at| {
        let far = Thing::stack(format!("far {at}")).sized(848.0, 576.0);
        let far = dressed(far.holding([words(format!("says {at}"))]));
        faded(Thing::stack(format!("huge {at}")).sized(800.0, 540.0)).holding([far])
    };
    let huge = in_a_scene((0..60).map(huge));
    let huge = drawn(window, huge, 0, nothing);
    assert!((1..=8).contains(&huge.layers), "{huge:?}");
    assert!(huge.layer_bytes <= huge.counted, "{huge:?}");
    assert!(huge.counted <= 256 * MIB, "{huge:?}");
}

struct Trial;

impl ApplicationHandler for Trial {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let unseen = Window::default_attributes()
            .with_visible(false)
            .with_active(false);
        let window = event_loop.create_window(unseen).expect("a window");
        no_page_has_a_layer(&window);
        what_is_faded_in_a_scene_is_counted_and_has_a_bound(&window);
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// One test: a process has one event loop.
#[test]
fn only_so_much_of_a_page_is_drawn_into_pictures_of_its_own() {
    let event_loop = EventLoop::builder().with_any_thread(true).build();
    let event_loop = event_loop.expect("an event loop");
    event_loop.run_app(&mut Trial).expect("it ran");
}
