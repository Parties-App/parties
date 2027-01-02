//! How what lies in a scene gets to another place, and where it comes from
//! (`docs/architecture/21-plugins.md`, section 5.2).

mod common;

use common::page::{Begins, PageHarness, pressed};
use parties_plugin_api::page::{Curve, Motion, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

const RED: [u8; 3] = [200, 10, 10];
const GREEN: [u8; 3] = [10, 200, 10];

fn begins() -> Begins {
    Begins {
        size: (400, 300),
        moving: true,
        ..Begins::default()
    }
}

/// A scene as large as the window.
fn scene(things: impl IntoIterator<Item = Thing>) -> Thing {
    Thing::scene("scene", 400.0, 300.0)
        .filling()
        .reaching()
        .holding(things)
}

fn card(x: f32, y: f32) -> Thing {
    Thing::row("card")
        .sized(40.0, 60.0)
        .painted(RED)
        .at(x, y)
        .moving(200)
}

fn beside() -> Thing {
    Thing::row("beside")
        .sized(20.0, 20.0)
        .painted(GREEN)
        .at(300.0, 50.0)
}

#[test]
fn it_goes_to_its_new_place_in_the_time_the_page_says() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0), beside()]), begins());
    let turned = card(250.0, 150.0).placed(|place| {
        (place.degrees, place.scale) = (90.0, 2.0);
    });
    harness.show(scene([turned, beside()]));
    harness.drawn_in(RED).is_at(50.0, 50.0);
    harness.play(100);
    let half = harness.drawn_in(RED);
    half.is_at(150.0, 100.0);
    assert!((half.degrees - 45.0).abs() < 0.5, "{half:?}");
    assert!((half.scale - 1.5).abs() < 0.01, "{half:?}");
    harness.play(100);
    let there = harness.drawn_in(RED);
    there.is_at(250.0, 150.0);
    assert!((there.degrees - 90.0).abs() < 0.01, "{there:?}");
    assert!((there.scale - 2.0).abs() < 0.001, "{there:?}");
    harness.drawn_in(GREEN).is_at(300.0, 50.0);
}

#[test]
fn it_waits_before_it_goes() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0)]), begins());
    let later = card(250.0, 50.0).goes(Motion {
        ms: 200,
        delay_ms: 300,
        curve: Curve::Linear,
    });
    harness.show(scene([later]));
    harness.play(290);
    harness.drawn_in(RED).is_at(50.0, 50.0);
    harness.play(110);
    harness.drawn_in(RED).is_at(150.0, 50.0);
    harness.play(100);
    harness.drawn_in(RED).is_at(250.0, 50.0);
}

#[test]
fn on_its_way_it_turns_to_another_place_from_where_it_is() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0)]), begins());
    harness.show(scene([card(250.0, 50.0)]));
    harness.play(100);
    harness.show(scene([card(150.0, 250.0)]));
    harness.drawn_in(RED).is_at(150.0, 50.0);
    harness.play(100);
    harness.drawn_in(RED).is_at(150.0, 150.0);
    harness.play(100);
    harness.drawn_in(RED).is_at(150.0, 250.0);
}

#[test]
fn a_page_that_comes_again_begins_nothing_anew() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0), beside()]), begins());
    harness.show(scene([card(250.0, 50.0), beside()]));
    for (part, name) in [(1, "one"), (2, "two"), (3, "three")] {
        harness.play(50);
        // Something else of the page is another one, and of the thing nothing is.
        harness.show(scene([card(250.0, 50.0), beside().named(name)]));
        harness.drawn_in(RED).is_at(50.0 + 50.0 * part as f32, 50.0);
    }
    harness.play(50);
    harness.drawn_in(RED).is_at(250.0, 50.0);
}

#[test]
fn without_a_motion_it_is_there_at_once() {
    let still = |x| card(x, 50.0).styled(|style| style.motion = None);
    let mut harness = PageHarness::with(scene([still(50.0)]), begins());
    harness.show(scene([still(250.0)]));
    harness.drawn_in(RED).is_at(250.0, 50.0);
    // Also where it was on its way.
    harness.show(scene([card(50.0, 50.0)]));
    harness.play(100);
    harness.show(scene([still(50.0)]));
    harness.drawn_in(RED).is_at(150.0, 50.0);
    harness.show(scene([still(200.0)]));
    harness.drawn_in(RED).is_at(200.0, 50.0);
}

#[test]
fn what_is_on_its_way_is_pressed_where_it_is() {
    let button = |x| {
        Thing::button("go", Weight::Normal, "")
            .sized(40.0, 40.0)
            .painted(RED)
            .at(x, 50.0)
            .moving(200)
    };
    let mut harness = PageHarness::with(scene([button(50.0)]), begins());
    harness.show(scene([button(250.0)]));
    harness.play(100);
    harness.press_at((250.0, 50.0));
    assert_eq!(harness.acted(), []);
    harness.press_at((150.0, 50.0));
    assert_eq!(harness.acted(), [pressed("go")]);
}

#[test]
fn what_is_new_comes_from_its_entrance_and_what_goes_is_gone() {
    let dealt = || card(250.0, 50.0).from((50.0, 250.0), 0.0);
    let mut harness = PageHarness::with(scene([beside()]), begins());
    harness.show(scene([beside(), dealt()]));
    let first = harness.drawn_in(RED);
    first.is_at(50.0, 250.0);
    assert_eq!(first.opacity, 0.0);
    harness.play(100);
    let half = harness.drawn_in(RED);
    half.is_at(150.0, 150.0);
    assert!((half.opacity - 0.5).abs() < 0.02, "{half:?}");
    harness.play(100);
    let there = harness.drawn_in(RED);
    there.is_at(250.0, 50.0);
    assert_eq!(there.opacity, 1.0);
    harness.show(scene([beside()]));
    assert_eq!(harness.all_in(RED), []);
}

#[test]
fn nothing_comes_from_anywhere_on_the_first_page_or_when_it_was_there() {
    let dealt = || card(250.0, 50.0).from((50.0, 250.0), 0.0);
    let mut harness = PageHarness::with(scene([dealt()]), begins());
    harness.drawn_in(RED).is_at(250.0, 50.0);

    harness.board.set_seen(false);
    harness.pass();
    harness.board.set_seen(true);
    harness.pass();
    harness.drawn_in(RED).is_at(250.0, 50.0);

    harness.tree.resize(800, 600);
    harness.pass();
    harness.drawn_in(RED).is_at(500.0, 100.0);

    // It lay elsewhere on the page before.
    let held = scene([Thing::stack("holder")
        .at(200.0, 150.0)
        .holding([Thing::row("card").sized(40.0, 60.0).painted(RED)])]);
    harness.show(held);
    harness.show(scene([dealt()]));
    harness.drawn_in(RED).is_at(500.0, 100.0);
}

#[test]
fn of_a_page_nobody_sees_all_is_at_its_place() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0), beside()]), begins());
    // In the middle of its way.
    harness.show(scene([card(250.0, 50.0), beside()]));
    harness.play(100);
    harness.board.set_seen(false);
    harness.pass();
    harness.drawn_in(RED).is_at(250.0, 50.0);
    // And what came meanwhile.
    let dealt = Thing::row("dealt").sized(10.0, 10.0).painted([1, 2, 3]);
    let dealt = dealt.at(100.0, 100.0).moving(200).from((0.0, 0.0), 0.0);
    harness.show(scene([card(50.0, 50.0), beside(), dealt]));
    harness.board.set_seen(true);
    harness.pass();
    harness.drawn_in(RED).is_at(50.0, 50.0);
    harness.drawn_in([1, 2, 3]).is_at(100.0, 100.0);
    // From then on things move again, also when nothing came meanwhile.
    harness.board.set_seen(false);
    harness.pass();
    harness.board.set_seen(true);
    harness.pass();
    harness.show(scene([card(250.0, 50.0), beside()]));
    harness.play(100);
    harness.drawn_in(RED).is_at(150.0, 50.0);
}

#[test]
fn whoever_wants_less_motion_has_none() {
    let mut harness = PageHarness::with(scene([card(50.0, 50.0), beside()]), begins());
    harness.show(scene([card(250.0, 50.0), beside()]));
    harness.play(100);
    harness.still.set(true);
    harness.pass();
    harness.drawn_in(RED).is_at(250.0, 50.0);
    let dealt = Thing::row("dealt").sized(10.0, 10.0).painted([1, 2, 3]);
    let dealt = dealt.at(100.0, 100.0).moving(200).from((0.0, 0.0), 0.0);
    harness.show(scene([card(50.0, 50.0), beside(), dealt]));
    harness.drawn_in(RED).is_at(50.0, 50.0);
    harness.drawn_in([1, 2, 3]).is_at(100.0, 100.0);
    harness.still.set(false);
    harness.pass();
    harness.show(scene([card(250.0, 50.0), beside()]));
    harness.play(100);
    harness.drawn_in(RED).is_at(150.0, 50.0);
}

#[test]
fn how_much_is_seen_of_it_goes_as_well() {
    let pale = |opacity| card(50.0, 50.0).styled(|style| style.opacity = opacity);
    let mut harness = PageHarness::with(scene([pale(1.0)]), begins());
    harness.show(scene([pale(0.2)]));
    harness.play(100);
    let half = harness.drawn_in(RED).opacity;
    assert!((half - 0.6).abs() < 0.02, "{half}");
    harness.play(100);
    assert_eq!(harness.drawn_in(RED).opacity, 0.2);
    harness.show(scene([pale(1.0)]));
    harness.play(200);
    assert_eq!(harness.drawn_in(RED).opacity, 1.0);
}

/// It gets a picture of its own by where the scene was, and none when it is laid out where
/// it is cut. The toolkit has not painted what was between.
#[test]
fn what_was_fading_and_is_cut_in_a_scene_of_another_size_fades_no_more() {
    let in_a_scene = |width: f32, at: f32, opacity: f32| {
        let it = Thing::row("it").sized(300.0, 300.0).painted(RED);
        let it = it.at(at, at).moving(200);
        Thing::scene("scene", width, width * 0.75)
            .filling()
            .reaching()
            .holding([it.styled(|style| style.opacity = opacity)])
    };
    let mut harness = PageHarness::with(in_a_scene(1_600.0, 600.0, 0.2), begins());
    harness.show(in_a_scene(1_600.0, 600.0, 1.0));
    harness.play(100);
    let half = harness.drawn_in(RED);
    assert!((half.opacity - 0.6).abs() < 0.02, "{half:?}");
    harness.show(in_a_scene(400.0, 100.0, 0.5));
    for _ in 0..5 {
        let pale = harness.drawn_in(RED);
        assert!((pale.seen - 0.5).abs() < 0.01, "{pale:?}");
        assert!(pale.opacity >= 1.0, "{pale:?}");
        harness.play(20);
    }
}

#[test]
fn a_whole_turn_is_one_and_goes_the_way_the_page_says() {
    let turned = |degrees| card(100.0, 100.0).placed(|place| place.degrees = degrees);
    for (from, to, half) in [
        (0.0, 360.0, 180.0_f32),
        (0.0, 180.0, 90.0),
        (0.0, -180.0, -90.0),
        (-90.0, 180.0, 45.0),
        (350.0, 0.0, 175.0),
    ] {
        let mut harness = PageHarness::with(scene([turned(from)]), begins());
        harness.show(scene([turned(to)]));
        harness.play(100);
        let drawn = harness.drawn_in(RED).degrees;
        let off = (drawn - half).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 1.0, "{from} to {to}: {drawn}");
        harness.play(100);
        let off = (harness.drawn_in(RED).degrees - to).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 0.1, "{from} to {to}");
    }
}

#[test]
fn a_scene_of_another_size_has_its_things_at_their_places_at_once() {
    let in_a_scene = |width: f32| {
        let place = |x| {
            [Thing::row("card")
                .sized(40.0, 60.0)
                .painted(RED)
                .at(x, 50.0)
                .moving(200)]
        };
        Thing::scene("scene", width, width * 0.75)
            .filling()
            .reaching()
            .holding(place(100.0))
    };
    let mut harness = PageHarness::with(in_a_scene(400.0), begins());
    harness.show(in_a_scene(800.0));
    harness.drawn_in(RED).is_at(50.0, 25.0);
}

#[test]
fn of_more_than_a_whole_turn_only_the_rest_counts() {
    let turned = |degrees: f32| {
        let card = card(200.0, 150.0).placed(|place| place.degrees = degrees);
        scene([card])
    };
    let mut harness = PageHarness::with(turned(36_000.0 - 270.0), begins());
    let drawn = harness.drawn_in(RED);
    assert!((drawn.degrees - 90.0).abs() < 0.1, "{drawn:?}");
    harness.show(turned(-400.0));
    harness.play(200);
    let drawn = harness.drawn_in(RED);
    assert!((drawn.degrees + 40.0).abs() < 0.1, "{drawn:?}");
}
