//! Nothing of a page is drawn into a picture of its own first. Each of these
//! layers has a texture as large as what it holds, up to the whole window, and a
//! page can have two thousand nodes: a card has no room for that.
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
}

struct Card(Arc<Mutex<Drawn>>);

impl RenderEngine for Card {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn render(&mut self, list: &RenderList, _: WindowHandle<'_>, _: DisplayHandle<'_>) -> bool {
        let mut drawn = self.0.lock().expect("no panic");
        drawn.frames += 1;
        drawn.rects = list.rects.len();
        drawn.images = list.images.len();
        drawn.layers = drawn.layers.max(list.layers.len());
        true
    }
}

/// What is drawn of `page` once it has so many pictures: `act` is what is done
/// on it before.
fn drawn(window: &Window, page: Thing, images: usize, act: impl FnOnce(&mut PageHarness)) -> Drawn {
    let begins = Begins {
        size: (1_108, 708),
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
        let seen = *seen.lock().expect("no panic");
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
    thing.filled(ThemeColor::Raised).styled(|style| {
        style.border = Some(Color::Theme(ThemeColor::Line));
        style.radius = 6.0;
        style.shadow = Some(Shadow::Large);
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
        let drawn = drawn(window, page, 0, nothing);
        assert!(drawn.rects >= many, "{what}: {drawn:?}");
        assert_eq!(drawn.layers, 0, "{what}: {drawn:?}");
    }

    let one_of_each = drawn(window, one_of_each(), 6, |harness| {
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

struct Trial;

impl ApplicationHandler for Trial {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let unseen = Window::default_attributes()
            .with_visible(false)
            .with_active(false);
        let window = event_loop.create_window(unseen).expect("a window");
        no_page_has_a_layer(&window);
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// One test: a process has one event loop.
#[test]
fn nothing_of_a_page_is_drawn_into_a_picture_of_its_own() {
    let event_loop = EventLoop::builder().with_any_thread(true).build();
    let event_loop = event_loop.expect("an event loop");
    event_loop.run_app(&mut Trial).expect("it ran");
}
