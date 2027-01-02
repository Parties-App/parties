//! Scenes of a page (`docs/architecture/21-plugins.md`, section 5.2): what lies in
//! one is where it says, as large as there is room, and is pressed where it is
//! seen.

mod common;

use common::{
    page::{Begins, PageHarness, pressed},
    scene::Drawn,
};
use parties_plugin_api::page::{TextRole, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

const RED: [u8; 3] = [200, 10, 10];
const GREEN: [u8; 3] = [10, 200, 10];
const BLUE: [u8; 3] = [10, 10, 200];

fn sized(width: u32, height: u32) -> Begins {
    Begins {
        size: (width, height),
        ..Begins::default()
    }
}

fn scene(width: f32, height: f32, things: impl IntoIterator<Item = Thing>) -> Thing {
    let scene = Thing::scene("scene", width, height).filling().reaching();
    Thing::column("root")
        .filling()
        .reaching()
        .holding([scene.holding(things)])
}

fn card(key: &str, rgb: [u8; 3]) -> Thing {
    Thing::row(key).sized(40.0, 60.0).painted(rgb)
}

#[test]
fn a_scene_is_as_large_as_there_is_room_and_in_the_middle() {
    let things = || [card("card", RED).at(100.0, 50.0)];
    let mut harness = PageHarness::with(scene(400.0, 300.0, things()), sized(800, 600));
    harness.drawn_in(RED).is_at(200.0, 100.0);
    assert_eq!(harness.drawn_in(RED).width, 80.0);

    // It is wider than it has to be: what is left over is at both sides.
    harness.tree.resize(1_000, 300);
    harness.pass();
    let card = harness.drawn_in(RED);
    card.is_at(300.0 + 100.0, 50.0);
    assert_eq!((card.width, card.height), (40.0, 60.0));

    harness.tree.resize(200, 600);
    harness.pass();
    let card = harness.drawn_in(RED);
    card.is_at(50.0, 225.0 + 25.0);
    assert_eq!((card.width, card.height), (20.0, 30.0));
}

#[test]
fn a_thing_is_turned_and_larger_around_its_middle() {
    let turned = card("card", RED).at(300.0, 200.0).placed(|place| {
        (place.degrees, place.scale) = (30.0, 1.5);
    });
    let mut harness = PageHarness::with(scene(800.0, 600.0, [turned]), sized(400, 300));
    let card = harness.drawn_in(RED);
    card.is_at(150.0, 100.0);
    assert!((card.degrees - 30.0).abs() < 0.01, "{card:?}");
    assert!((card.scale - 0.75).abs() < 0.001, "{card:?}");
}

#[test]
fn what_has_no_place_is_in_the_middle_of_the_scene() {
    let mut harness = PageHarness::with(scene(400.0, 300.0, [card("card", RED)]), sized(400, 300));
    harness.drawn_in(RED).is_at(200.0, 150.0);
}

#[test]
fn the_one_above_is_drawn_last_and_has_the_press() {
    let button = |key: &str, rgb| {
        Thing::button(key, Weight::Normal, "")
            .sized(80.0, 80.0)
            .painted(rgb)
            .at(100.0, 100.0)
    };
    let pile = |above: i16| {
        [
            button("low", RED).placed(|place| place.above = above),
            button("first", GREEN),
            button("second", BLUE),
        ]
    };
    let order = |harness: &mut PageHarness| {
        let quads = harness.quads();
        [RED, GREEN, BLUE].map(|rgb| {
            let is_it = |quad: &lurq::layout::quad::Quad| match quad.content {
                lurq::layout::quad::QuadContent::Rect { color, .. } => {
                    [color.r(), color.g(), color.b()] == rgb
                }
                _ => false,
            };
            quads.iter().position(is_it).expect("it is drawn")
        })
    };
    let mut harness = PageHarness::with(scene(400.0, 300.0, pile(0)), sized(800, 600));
    let [red, green, blue] = order(&mut harness);
    assert!(red < green && green < blue);
    harness.press_at((200.0, 200.0));
    assert_eq!(harness.acted(), [pressed("second")]);

    // Only what is above changes: the page that follows has the same nodes.
    harness.show(scene(400.0, 300.0, pile(3)));
    let [red, green, blue] = order(&mut harness);
    assert!(green < blue && blue < red);
    harness.press_at((200.0, 200.0));
    assert_eq!(harness.acted(), [pressed("low")]);
}

#[test]
fn a_turned_button_is_pressed_where_it_is_seen() {
    let button = Thing::button("go", Weight::Normal, "")
        .sized(200.0, 40.0)
        .painted(RED)
        .at(200.0, 150.0)
        .placed(|place| place.degrees = 90.0);
    let mut harness = PageHarness::with(scene(400.0, 300.0, [button]), sized(800, 600));
    // It stands upright: 80 wide and 400 high.
    harness.press_at((400.0, 300.0 - 180.0));
    assert_eq!(harness.acted(), [pressed("go")]);
    harness.press_at((400.0 + 120.0, 300.0));
    assert_eq!(harness.acted(), []);
}

#[test]
fn what_is_pressed_is_as_large_on_the_screen_as_everywhere() {
    for (touch, least) in [(false, 28.0), (true, 44.0)] {
        let button = Thing::button("go", Weight::Normal, "")
            .sized(20.0, 20.0)
            .painted(RED)
            .at(200.0, 150.0);
        let begins = Begins {
            touch,
            ..sized(200, 150)
        };
        let mut harness = PageHarness::with(scene(400.0, 300.0, [button]), begins);
        let drawn = harness.drawn_in(RED);
        assert_eq!((drawn.width, drawn.height), (least, least));
        drawn.is_at(100.0, 75.0);
    }
}

fn letters(harness: &mut PageHarness) -> Vec<(String, f32, Drawn)> {
    let quads = harness.quads();
    let texts = quads.iter().filter_map(|quad| match &quad.content {
        lurq::layout::quad::QuadContent::Text { text, style, .. } => {
            let drawn = Drawn::of(quad);
            Some((text.to_string(), style.font_size * drawn.scale, drawn))
        }
        _ => None,
    });
    texts.collect()
}

#[test]
fn a_text_grows_with_its_scene_and_is_never_too_small() {
    let text = || {
        [Thing::line("name", TextRole::Body, "Mira")
            .wide(100.0)
            .at(200.0, 150.0)]
    };
    let mut harness = PageHarness::with(scene(400.0, 300.0, text()), sized(400, 300));
    let own = letters(&mut harness)[0].1;
    for (size, scale) in [(800, 2.0), (600, 1.5), (40, 0.1)] {
        harness.tree.resize(size, size * 3 / 4);
        harness.pass();
        let shown = letters(&mut harness)[0].1;
        let wanted = (own * scale).max(11.0);
        // With less it is made for steps of the size, and never below.
        assert!(
            shown >= wanted - 0.01 && shown < wanted * 1.05,
            "{size}: {shown} and not {wanted}"
        );
    }
    // Here its letters would be pictures of a size nobody has use for.
    harness.tree.resize(20, 15);
    harness.pass();
    assert!(
        letters(&mut harness)
            .iter()
            .all(|(text, ..)| text.is_empty())
    );
}

#[test]
fn what_shrinks_to_nothing_takes_its_controls_with_it() {
    let chip = |scale: f32| {
        let button = Thing::button("it", Weight::Normal, "Press").sized(40.0, 20.0);
        let button = button.painted([1, 2, 3]);
        let holder = Thing::stack("holder").holding([button]);
        let holder = holder.at(200.0, 150.0).placed(|place| place.scale = scale);
        scene(400.0, 300.0, [holder])
    };
    let mut harness = PageHarness::with(chip(0.5), sized(400, 300));
    // Small, it is as large as what is pressed has to be.
    assert!(harness.drawn_in([1, 2, 3]).height > 27.0);
    harness.show(chip(0.0));
    let drawn = harness.drawn_in([1, 2, 3]);
    assert!(drawn.width < 1.0 && drawn.height < 1.0, "{drawn:?}");
    harness.press_at((200.0, 150.0));
    assert_eq!(harness.acted(), []);
}
