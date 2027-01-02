//! What a person uses in a scene that is drawn in another size, and turned.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::{PHRASE, hint, moved, toggled, typed},
    scene::Drawn,
};
use lurq::{app::events::MouseButton, node::color::Color};
use parties_plugin_api::page::{Curve, Element, Motion, Weight};
use parties_ui::{
    fixtures::plugin_pages::Thing,
    theme::{LightId, Tokens},
};

const RED: [u8; 3] = [200, 10, 10];

/// A scene of 400 by 300, drawn twice as large.
fn twice(things: impl IntoIterator<Item = Thing>) -> PageHarness {
    PageHarness::with(
        scene(things),
        Begins {
            moving: true,
            ..Begins::default()
        },
    )
}

fn scene(things: impl IntoIterator<Item = Thing>) -> Thing {
    let scene = Thing::scene("scene", 400.0, 300.0);
    scene.filling().reaching().holding(things)
}

fn pulls(harness: &mut PageHarness, from: (f32, f32), to: (f32, f32)) {
    harness.tree.mouse_move(from.0, from.1);
    harness.tree.mouse_down(from.0, from.1, MouseButton::Left);
    harness.pass();
    harness.tree.mouse_move(to.0, to.1);
    harness.pass();
}

#[test]
fn a_slider_follows_the_pointer_however_it_is_turned() {
    // Along its length of 216 its thumb has 200 to go.
    let slider = |degrees| {
        let slider = Thing::slider("it", "Raise", 0.0, [0.0, 100.0, 1.0]);
        let slider = slider.sized(216.0, 20.0).at(200.0, 150.0);
        slider.placed(|place| place.degrees = degrees)
    };
    for (degrees, along) in [(0.0, (1.0, 0.0)), (90.0, (0.0, 1.0)), (180.0, (-1.0, 0.0))] {
        let mut harness = twice([slider(degrees)]);
        // So far from its middle, which is in that of the window.
        let at = |far: f32| (400.0 + along.0 * far * 2.0, 300.0 + along.1 * far * 2.0);
        pulls(&mut harness, at(-50.0), at(25.0));
        assert_eq!(
            harness.acted(),
            [moved("it", 25.0), moved("it", 63.0)],
            "{degrees}"
        );
        assert_eq!(harness.focused().as_deref(), Some("it"));
        harness.let_go(at(25.0));
        // The keys go on from there.
        harness.key("ArrowRight");
        assert_eq!(harness.acted(), [moved("it", 64.0)], "{degrees}");
        // The pointer has nothing of it any more.
        let (x, y) = at(0.0);
        harness.tree.mouse_move(x, y);
        harness.pass();
        assert_eq!(harness.acted(), []);
    }
}

#[test]
fn one_that_is_off_is_not_moved() {
    let slider = Thing::slider("it", "Raise", 0.0, [0.0, 100.0, 1.0]).changed(|element| {
        if let Element::Slider(slider) = element {
            slider.enabled = false;
        }
    });
    let mut harness = twice([slider.sized(216.0, 20.0).at(200.0, 150.0)]);
    pulls(&mut harness, (400.0, 300.0), (450.0, 300.0));
    assert_eq!(harness.acted(), []);
}

#[test]
fn a_switch_and_a_field_are_used_where_they_are_seen() {
    let things = || {
        [
            Thing::toggle("switch", "", false).at(100.0, 50.0),
            Thing::field("field", "Name", "")
                .wide(100.0)
                .at(300.0, 250.0),
        ]
    };
    let mut harness = twice(things());
    harness.press_at((200.0, 100.0));
    assert_eq!(harness.acted(), [toggled("switch", true)]);
    harness.press_at((600.0, 500.0));
    harness.types("Mo");
    assert_eq!(harness.acted(), [typed("field", "M"), typed("field", "Mo")]);
}

#[test]
fn a_hint_stands_above_where_its_button_is_drawn() {
    let button = |x: f32| {
        Thing::sign("cross", "close", "Remove")
            .sized(40.0, 40.0)
            .at(x, 200.0)
    };
    let mut harness = twice([button(300.0)]);
    harness.tree.mouse_move(600.0, 400.0);
    harness.pass();
    harness.advance(600);
    let (text, [x, y, width, height]) = hint(&mut harness).expect("a hint");
    assert_eq!(text, "Remove");
    assert!((x + width / 2.0 - 600.0).abs() < 1.0, "{x} {width}");
    // The button is 80 high on the screen, and there are 6 between them.
    assert!(
        (y + height - (400.0 - 40.0 - 6.0)).abs() < 1.0,
        "{y} {height}"
    );

    // It goes along with another size of the window.
    let mut harness = twice([button(300.0)]);
    harness.key("Tab");
    harness.tree.resize(400, 300);
    harness.pass();
    let [x, _, width, _] = hint(&mut harness).expect("a hint").1;
    assert!((x + width / 2.0 - 300.0).abs() < 1.0, "{x} {width}");
}

#[test]
fn a_hint_waits_until_its_button_is_there() {
    let button = |x: f32| {
        Thing::sign("cross", "close", "Remove")
            .sized(40.0, 40.0)
            .at(x, 200.0)
            .goes(Motion {
                ms: 300,
                delay_ms: 0,
                curve: Curve::Linear,
            })
    };
    let mut harness = twice([button(100.0)]);
    harness.key("Tab");
    assert!(hint(&mut harness).is_some());
    harness.show(scene([button(300.0)]));
    assert_eq!(hint(&mut harness), None);
    harness.play(290);
    assert_eq!(hint(&mut harness), None);
    harness.play(20);
    let [x, _, width, _] = hint(&mut harness).expect("it is there").1;
    assert!((x + width / 2.0 - 600.0).abs() < 1.0, "{x} {width}");
}

#[test]
fn what_a_field_says_stands_under_where_it_is_drawn() {
    let field = Thing::field("field", "Name", "").sized(100.0, 30.0);
    let mut harness = twice([field.at(200.0, 50.0)]);
    harness.press_at((400.0, 100.0));
    harness.pastes(PHRASE);
    let note = harness.drawn_over();
    let [x, y, width, _] = note.expect("it says why");

    // From 300 to 500 on the screen, and down to 130.
    assert!((x - 300.0).abs() < 1.0, "{x}");
    assert!(y > 130.0 && y < 145.0, "{y}");
    assert!(width >= 200.0, "{width}");
}

#[test]
fn nothing_is_said_of_a_button_nobody_sees() {
    let button = Thing::sign("cross", "close", "Remove").sized(40.0, 40.0);
    let button = button.at(200.0, 150.0).styled(|style| style.opacity = 0.0);
    let mut harness = twice([button]);
    harness.key("Tab");
    assert_eq!(hint(&mut harness), None);
    assert_eq!(harness.all_in(RED), []);
}

fn button(key: &str, above: i16) -> Thing {
    Thing::button(key, Weight::Normal, key)
        .sized(60.0, 30.0)
        .at(200.0, 150.0)
        .placed(|place| place.above = above)
}

#[test]
fn tab_goes_through_a_scene_in_the_order_of_the_page() {
    for above in [[0, 0, 0], [3, 2, 1], [1, -5, 7]] {
        let [one, two, three] = above;
        let hand = Thing::row("two").at(200.0, 150.0).placed(|place| {
            place.above = two;
        });
        let hand = hand.holding(
            ["two a", "two b"].map(|key| Thing::button(key, Weight::Normal, key).sized(40.0, 30.0)),
        );
        let page = Thing::column("root").filling().reaching().holding([
            Thing::button("before", Weight::Normal, "before"),
            scene([button("one", one), hand, button("three", three)]),
            Thing::button("behind", Weight::Normal, "behind"),
        ]);
        let mut harness = PageHarness::new(page);
        let order = ["before", "one", "two a", "two b", "three", "behind"];
        for key in order {
            harness.key("Tab");
            assert_eq!(harness.focused().as_deref(), Some(key), "{above:?}");
        }
        for key in order.iter().rev().skip(1) {
            harness.shift_tab();
            assert_eq!(harness.focused().as_deref(), Some(*key), "{above:?}");
        }
    }
}

/// Where the ring of the keyboard is drawn, and how wide it is on the screen. `None`
/// while nothing of it is seen.
fn ring_if_any(harness: &mut PageHarness) -> Option<(Drawn, f32)> {
    let ring = Tokens::for_light(LightId::default()).focus_ring;
    let quads = harness.quads();
    quads.iter().find_map(|quad| {
        let line = quad.border.as_ref()?.top?;
        let of = |color: Color| (color.r(), color.g(), color.b());
        let is_seen = of(line.color) == of(ring) && line.color.a() > 0;
        let drawn = Drawn::of(quad);
        is_seen.then_some((drawn, line.width * drawn.scale))
    })
}

fn ring(harness: &mut PageHarness) -> (Drawn, f32) {
    ring_if_any(harness).expect("the keyboard is there")
}

#[test]
fn the_ring_is_as_wide_and_as_far_off_however_large_the_scene_is_drawn() {
    let out = [1.0_f32, 0.5, 2.0, 2.5].map(|zoom| {
        let begins = Begins {
            size: ((400.0 * zoom) as u32, (300.0 * zoom) as u32),
            moving: true,
            ..Begins::default()
        };
        // On the screen it is 120 by 60 each time.
        let button = button("go", 0).sized(120.0 / zoom, 60.0 / zoom);
        let mut harness = PageHarness::with(scene([button]), begins);
        harness.key("Tab");
        harness.play(300);
        let (drawn, width) = ring(&mut harness);
        assert!((width - 2.0).abs() < 0.05, "{zoom}: {width}");
        drawn.width - 120.0
    });
    assert!(out.iter().all(|one| (one - out[0]).abs() < 0.5), "{out:?}");
}

#[test]
fn the_ring_is_as_wide_on_the_screen_and_goes_with_its_thing() {
    let small = |x: f32| {
        let button = button("go", 0).placed(|place| place.x = x);
        scene([button.moving(200)])
    };
    let begins = Begins {
        size: (100, 75),
        moving: true,
        ..Begins::default()
    };
    let mut harness = PageHarness::with(small(100.0), begins);
    harness.key("Tab");
    harness.play(300);
    let (drawn, width) = ring(&mut harness);
    drawn.is_at(25.0, 37.5);
    assert!((width - 2.0).abs() < 0.01, "{width}");
    harness.show(small(300.0));
    harness.play(100);
    ring(&mut harness).0.is_at(50.0, 37.5);
    assert_eq!(harness.focused().as_deref(), Some("go"));
}

#[test]
fn what_is_on_its_way_to_another_size_has_no_ring_until_it_is_there() {
    for lies_in_it in [false, true] {
        for to in [0.0, 0.1, 0.5, 3.0] {
            let at = |scale: f32| {
                let go = Thing::button("go", Weight::Normal, "").sized(100.0, 40.0);
                let thing = if lies_in_it {
                    Thing::stack("hand").sized(120.0, 60.0).holding([go])
                } else {
                    go
                };
                let thing = thing.at(200.0, 150.0).goes(Motion {
                    ms: 1_000,
                    delay_ms: 0,
                    curve: Curve::Linear,
                });
                scene([thing.placed(|place| place.scale = scale)])
            };
            let mut harness = PageHarness::with(
                at(1.0),
                Begins {
                    moving: true,
                    ..Begins::default()
                },
            );
            harness.key("Tab");
            harness.play(300);
            for scale in [to, 1.0] {
                harness.show(at(scale));
                for millis in (0..1_400).step_by(10) {
                    if let Some((_, width)) = ring_if_any(&mut harness) {
                        let told = format!("{lies_in_it}, to {scale}, {millis} ms: {width}");
                        assert!(width < 2.05, "{told}");
                        let is_there = !(10..1_000).contains(&millis);
                        assert!(is_there, "{told}");
                    }
                    harness.advance(10);
                }
                // The keyboard is where it was, and that is seen again.
                if scale > 0.0 {
                    let (_, width) = ring(&mut harness);
                    assert!((width - 2.0).abs() < 0.05, "{width}");
                    assert_eq!(harness.focused().as_deref(), Some("go"), "{scale}");
                }
            }
        }
    }
}
