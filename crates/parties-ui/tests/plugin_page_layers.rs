//! Nothing of a page is drawn into a picture of its own first. Each of these
//! layers has a texture as large as what it holds, up to the whole window, and a
//! page can have two thousand nodes: a card has no room for that. Only what is faded in
//! a scene has one, and what these take together is counted and has a bound.
//!
//! A window that nobody sees draws pages for a card that is played.

#![cfg(windows)]

mod common;

use std::time::{Duration, Instant};

use common::{
    card::{Screen, on_a_window},
    page::{Begins, PageHarness},
};
use lurq::app::events::ScrollPhase;
use parties_plugin_api::{
    limits::MAX_PAGE_NODES,
    page::{
        Align, Color, Element, Justify, Picture, Progress, ProgressValue, Shadow, Shape, TextRole,
        ThemeColor, Weight,
    },
};
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::{Thing, button, cover, plain},
    model::{Avatar, Picture as Face},
};
use winit::window::Window;

const SMALL: (u32, u32) = (1_108, 708);
/// As large as a window gets on most screens there are.
const LARGE: (u32, u32) = (3_840, 2_160);
const MIB: usize = 1024 * 1024;

/// What the last frame was, and the most layers of any.
#[derive(Clone, Copy, Debug, Default)]
struct Drawn {
    rects: usize,
    layers: usize,
    /// What their textures take, and what the client counted for them.
    layer_bytes: usize,
    counted: usize,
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
    let mut screen = Screen::of(harness, window);
    let started = Instant::now();
    let mut most = Drawn::default();
    for frame in 1.. {
        let seen = screen.draws();
        most.rects = seen.rects;
        most.layers = most.layers.max(seen.layers.len());
        most.layer_bytes = most.layer_bytes.max(seen.layers.iter().sum());
        most.counted = screen.harness.board.layer_bytes().iter().sum();
        if frame >= 20 && seen.images >= images {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{seen:?}");
        // What comes and goes does so, half of it seen.
        screen.harness.advance(20);
        std::thread::sleep(Duration::from_millis(2));
    }
    most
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

    // Each almost as large as the scene, and with something in it that leaves it.
    let huge = |at| {
        let far = Thing::stack(format!("far {at}")).sized(600.0, 400.0);
        let far = dressed(far.holding([words(format!("says {at}"))]));
        let huge = Thing::stack(format!("huge {at}")).sized(500.0, 300.0);
        let huge = huge.styled(|style| {
            (style.align, style.justify) = (Align::Center, Justify::Center);
        });
        faded(huge).holding([far])
    };
    // One in the middle of the scene, and one that goes out of it.
    let of_huge = |x: f32| {
        let all = (0..60).map(|at| huge(at).at(x, 288.0));
        whole(Thing::scene("scene", 848.0, 576.0)).holding(all)
    };
    // What covers the scene to its edges is as large wherever it is.
    let cover = faded(Thing::stack("cover")).sized(848.0, 576.0);
    let cover = cover
        .filled(ThemeColor::Raised)
        .holding([words("says".to_owned())]);
    let scene = whole(Thing::scene("scene", 848.0, 576.0));
    let cover = scene.holding([cover.at(424.0, 288.0)]);
    let cover = drawn(window, cover, 0, nothing);
    assert_eq!(cover.layers, 1, "{cover:?}");
    assert!(cover.layer_bytes <= cover.counted, "{cover:?}");

    let cut = drawn(window, of_huge(600.0), 0, nothing);
    assert_eq!((cut.layers, cut.counted), (0, 0), "{cut:?}");
    let huge = drawn(window, of_huge(424.0), 0, nothing);
    assert!((1..=11).contains(&huge.layers), "{huge:?}");
    assert!(huge.layer_bytes <= huge.counted, "{huge:?}");
    assert!(huge.counted <= 256 * MIB, "{huge:?}");

    // What is round and has no look of its own is cut by the toolkit only if it is made
    // to, once it is turned.
    let round = |at| {
        let far = Thing::stack(format!("far {at}")).sized(840.0, 570.0);
        let far = far
            .filled(ThemeColor::Raised)
            .holding([words(format!("says {at}"))]);
        let round = Thing::stack(format!("round {at}")).sized(10.0, 10.0);
        let round = round.styled(|style| (style.radius, style.opacity) = (1.0, 0.5));
        round.holding([far]).placed(|place| place.degrees = 1.0)
    };
    let round = drawn(window, in_a_scene((0..64).map(round)), 0, nothing);
    assert!(round.layer_bytes <= round.counted, "{round:?}");
    assert!(round.counted <= 256 * MIB, "{round:?}");
}

/// A page comes with more of it than there is room for, and with less in the next one.
/// How large each is, is known only once it is laid out.
fn the_bound_is_kept_from_the_first_picture_on(window: &Window) {
    // So close to the middle of the scene that none is cut by the edge of it.
    let large = |count: usize, side: f32| {
        let all = (0..count).map(|at| {
            let side = side + at as f32 * 5.0;
            let thing = Thing::stack(format!("{side} {at}")).sized(side, side * 0.7);
            let thing = thing.at(414.0 + (at % 20) as f32, 280.0 + (at % 16) as f32);
            faded(dressed(thing)).holding([Thing::line(format!("says {at}"), TextRole::Label, "x")])
        });
        whole(Thing::scene("scene", 848.0, 576.0)).holding(all)
    };
    let begins = Begins {
        size: LARGE,
        ..Begins::default()
    };
    let mut screen = Screen::of(PageHarness::with(Thing::row("none"), begins), window);
    for (count, side) in [(50, 300.0), (10, 200.0), (60, 250.0)] {
        // Nothing is laid out before the window draws it.
        screen.harness.put(large(count, side));
        let mut most = 0;
        for picture in 0..10 {
            let layers = screen.draws().layers;
            let taken: usize = layers.iter().sum();
            let told = format!("{count} of {side}, {picture}: {} MiB", taken / MIB);
            assert!(taken <= 256 * MIB, "{told} for {}", layers.len());
            most = most.max(taken);
            screen.harness.tree.tick_timers_at(screen.harness.clock());
        }
        assert!(most > 0, "{count} of {side}");
        // What is too much for that is pale in its colours, the largest first.
        let counted = screen.harness.board.layer_bytes();
        assert!(count == 10 || counted.len() < count, "{counted:?}");
        assert!(count != 10 || counted.len() == 10, "{counted:?}");
    }
}

/// Only how far they are drawn beside themselves is another in the next page: nothing of
/// them is laid out elsewhere.
fn a_larger_shadow_is_weighed_as_well(window: &Window) {
    let all = |shadow: Option<Shadow>| {
        let all = (0..64).map(|at| {
            let thing = Thing::stack(format!("thing {at}")).sized(900.0, 900.0);
            let thing = thing.filled(ThemeColor::Raised).at(550.0, 550.0);
            let thing = thing.holding([Thing::line(format!("says {at}"), TextRole::Label, "x")]);
            faded(thing.styled(|style| style.shadow = shadow))
        });
        whole(Thing::scene("scene", 1_100.0, 1_100.0)).holding(all)
    };
    let begins = Begins {
        size: (1_100, 1_100),
        ..Begins::default()
    };
    let mut screen = Screen::of(PageHarness::with(all(None), begins), window);
    let before = screen.draws().layers.len();
    assert_eq!(before, 64);
    screen.harness.show(all(Some(Shadow::Large)));
    for picture in 0..10 {
        let layers = screen.draws().layers;
        let taken: usize = layers.iter().sum();
        let counted: usize = screen.harness.board.layer_bytes().iter().sum();
        let told = format!("{picture}: {taken} of {}, and {counted}", layers.len());
        assert!((50..64).contains(&layers.len()), "{told}");
        assert!(taken <= counted && counted <= 256 * MIB, "{told}");
        screen.harness.advance(16);
    }
}

/// What scrolls in something that is faded has gaps, and another part of it is seen with
/// every turn of the wheel.
fn what_is_scrolled_in_something_faded_keeps_its_picture(window: &Window) {
    for degrees in [0.0, 1.0] {
        let part = |at| {
            let part = Thing::stack(format!("part {at}")).sized(300.0, 40.0);
            part.filled(ThemeColor::Raised)
        };
        let scroll = Thing::scroll("scroll").sized(500.0, 200.0).gap(150.0);
        let thing = faded(Thing::stack("thing")).holding([scroll.holding((0..3).map(part))]);
        let thing = thing.at(424.0, 550.0);
        let thing = thing.placed(|place| place.degrees = degrees);
        let page = whole(Thing::scene("scene", 848.0, 1_100.0)).holding([thing]);
        let begins = Begins {
            size: (848, 1_100),
            ..Begins::default()
        };
        let mut screen = Screen::of(PageHarness::with(page, begins), window);
        let before = screen.draws().layers;
        assert_eq!(before.len(), 1, "{degrees}");
        let first = screen.harness.bounds("part 0");
        for turn in 1..12 {
            let phase = ScrollPhase::Scroll;
            screen.harness.tree.mouse_move(424.0, 550.0);
            (screen.harness.tree).scroll(424.0, 550.0, 0.0, -20.0, phase);
            screen.harness.pass();
            let layers = screen.draws().layers;
            assert_eq!(layers, before, "{degrees}, {turn}");
        }
        assert!(screen.harness.bounds("part 0")[1] < first[1] - 200.0);
    }
}

#[test]
fn only_so_much_of_a_page_is_drawn_into_pictures_of_its_own() {
    on_a_window(|window| {
        no_page_has_a_layer(window);
        what_is_faded_in_a_scene_is_counted_and_has_a_bound(window);
        the_bound_is_kept_from_the_first_picture_on(window);
        a_larger_shadow_is_weighed_as_well(window);
        what_is_scrolled_in_something_faded_keeps_its_picture(window);
    });
}
