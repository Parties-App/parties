//! What a page can do with its scenes and what it cannot: how much moves and is
//! faded at once, and scenes that are as bad as the types let them be.

mod common;

use common::page::{Begins, PageHarness, pressed};
use lurq::layout::quad::{Quad, QuadContent};
use parties_plugin_api::{
    limits::MAX_PAGE_NODES,
    page::{Curve, Entrance, Motion, Placement, TextRole, Weight},
};
use parties_ui::fixtures::plugin_pages::{
    Thing,
    moving::{Wild, all_roles, swarm, wild},
};

const CARD: [u8; 3] = [1, 2, 3];
/// So many things of one page move at once, and so many are faded as a whole.
const MOVING: usize = 256;
const FADED: usize = 64;

fn begins() -> Begins {
    Begins {
        size: (800, 600),
        moving: true,
        ..Begins::default()
    }
}

/// So many things in the first place or the second, a second apart.
fn crowd(count: usize, is_there: bool) -> Thing {
    let x = if is_there { 700.0 } else { 100.0 };
    let things = (0..count).map(|at| {
        let card = Thing::stack(format!("card {at}")).sized(8.0, 8.0);
        card.painted(CARD)
            .at(x, 10.0 + (at % 50) as f32 * 10.0)
            .moving(1_000)
    });
    let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
    scene.holding(things)
}

/// How many are on their way, and how many at the second place.
fn on_their_way(harness: &mut PageHarness, x: f32) -> (usize, usize) {
    let cards = harness.all_in(CARD);
    let there = cards.iter().filter(|card| (card.x - x).abs() < 0.5).count();
    (cards.len() - there, there)
}

#[test]
fn only_so_many_things_of_a_page_move_at_once_and_the_rest_is_there() {
    let mut harness = PageHarness::with(crowd(300, false), begins());
    harness.show(crowd(300, true));
    harness.play(500);
    assert_eq!(on_their_way(&mut harness, 700.0), (MOVING, 300 - MOVING));
    // Turned back on their way they take no more room than they had.
    harness.show(crowd(300, false));
    harness.play(200);
    assert_eq!(on_their_way(&mut harness, 100.0), (MOVING, 300 - MOVING));
    // And what is at its place has given its room back.
    harness.play(1_000);
    assert_eq!(on_their_way(&mut harness, 100.0), (0, 300));
    harness.show(crowd(300, true));
    harness.play(500);
    assert_eq!(on_their_way(&mut harness, 700.0), (MOVING, 300 - MOVING));
}

#[test]
fn only_so_many_things_are_faded_as_a_whole_and_the_rest_in_its_colours() {
    let pale = |opacity: f32| {
        let things = (0..100).map(|at| {
            let card = Thing::stack(format!("card {at}")).sized(8.0, 8.0);
            let card = card.painted(CARD).at(100.0, 10.0 + at as f32 * 5.0);
            card.styled(|style| style.opacity = opacity)
        });
        let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
        scene.holding(things)
    };
    let mut harness = PageHarness::with(pale(0.5), begins());
    for _ in 0..2 {
        let cards = harness.all_in(CARD);
        let as_a_whole = cards.iter().filter(|card| card.opacity < 0.6).count();
        assert_eq!((cards.len(), as_a_whole), (100, FADED));
        // Each is as pale as the others, one way or the other.
        for quad in harness.quads() {
            if let QuadContent::Rect { color, .. } = quad.content
                && [color.r(), color.g(), color.b()] == CARD
            {
                let seen = quad.opacity * f32::from(color.a()) / 255.0;
                assert!((seen - 0.5).abs() < 0.01, "{seen}");
            }
        }
        // What is not pale any more has given its room back.
        harness.show(pale(1.0));
        assert!(harness.all_in(CARD).iter().all(|card| card.opacity == 1.0));
        harness.show(pale(0.5));
    }
}

#[test]
fn what_is_faded_as_a_whole_is_so_in_another_scene_as_well() {
    // As many as there is room for, now in the one and now in the other.
    let in_scene = |its: usize| {
        let scenes = (0..2).map(|at| {
            let things = (0..FADED).filter(|_| at == its).map(|at| {
                let card = Thing::stack(format!("card {at}")).sized(8.0, 8.0);
                let card = card.painted(CARD).at(100.0, 10.0 + at as f32 * 8.0);
                card.styled(|style| style.opacity = 0.5)
            });
            let scene = Thing::scene(format!("scene {at}"), 800.0, 600.0);
            scene.filling().reaching().holding(things)
        });
        Thing::column("root").filling().reaching().holding(scenes)
    };
    let mut harness = PageHarness::with(in_scene(0), begins());
    for its in [0, 1, 0, 1] {
        harness.show(in_scene(its));
        harness.play(50);
        let cards = harness.all_in(CARD);
        let as_a_whole = cards.iter().filter(|card| card.opacity == 0.5).count();
        assert_eq!((cards.len(), as_a_whole), (FADED, FADED), "scene {its}");
    }
}

#[test]
fn what_goes_to_another_scene_has_not_moved_there() {
    let in_scene = |its: usize| {
        let scenes = (0..2).map(|at| {
            let scene = Thing::scene(format!("scene {at}"), 800.0, 600.0);
            let card = Thing::button("card", Weight::Normal, "").sized(80.0, 80.0);
            let card = card.painted(CARD).moving(1_000);
            // In the first one it is too small to be seen, and somewhere else.
            let card = card.at(100.0 + 600.0 * its as f32, 300.0);
            let card = card.placed(|place| place.scale = its as f32);
            scene.holding((at == its).then_some(card))
        });
        Thing::stack("root").filling().reaching().holding(scenes)
    };
    let mut harness = PageHarness::with(in_scene(0), begins());
    for its in [1, 0, 1, 0] {
        harness.show(in_scene(its));
        for _ in 0..3 {
            // It is drawn there for the first time, so it comes from nowhere: it takes a
            // press where it is seen, and none where it is not.
            harness.press_at((700.0, 300.0));
            harness.press_at((100.0, 300.0));
            let wanted = vec![pressed("card"); its];
            assert_eq!(harness.acted(), wanted, "scene {its}");
            harness
                .drawn_in(CARD)
                .is_at(100.0 + 600.0 * its as f32, 300.0);
            harness.advance(100);
        }
    }
}

#[test]
fn what_waits_in_its_colours_does_so_also_when_there_is_room_again() {
    let page = |crowd: usize, comes: bool| {
        let others = (0..crowd).map(|at| {
            let other = Thing::stack(format!("other {at}")).sized(8.0, 8.0);
            let other = other.at(50.0, 10.0 + at as f32 * 8.0);
            other.styled(|style| style.opacity = 0.5)
        });
        let card = Thing::stack("card").sized(80.0, 80.0).painted(CARD);
        let card = card.at(500.0, 300.0).styled(|style| {
            style.opacity = 0.5;
            style.motion = Some(Motion {
                ms: 200,
                delay_ms: 500,
                curve: Curve::Linear,
            });
            style.entrance = Some(Entrance {
                place: Some(Placement {
                    x: 300.0,
                    y: 300.0,
                    degrees: 0.0,
                    scale: 1.0,
                    above: 0,
                }),
                opacity: 0.1,
            });
        });
        let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
        scene.holding(others.chain(comes.then_some(card)))
    };
    let mut harness = PageHarness::with(page(FADED, false), begins());
    harness.show(page(FADED, true));
    for millis in (0..900).step_by(10) {
        if millis == 100 {
            harness.show(page(0, true));
        }
        let seen = harness.drawn_in(CARD).seen;
        let wanted = if millis < 500 { 0.1 } else { 0.5 };
        assert!((seen - wanted).abs() < 0.01, "{millis} ms: {seen}");
        harness.advance(10);
    }
    // At its place it is faded as a whole.
    assert_eq!(harness.drawn_in(CARD).opacity, 0.5);
}

#[test]
fn what_is_round_or_scrolls_ends_at_its_edge_however_it_is_turned() {
    let round = |thing: Thing| thing.styled(|style| style.radius = 4.0);
    let holder = |kind| match kind {
        "stack" => round(Thing::stack(kind)),
        "row" => round(Thing::row(kind)),
        "column" => round(Thing::column(kind)),
        _ => Thing::scroll(kind),
    };
    for kind in ["stack", "row", "column", "scroll"] {
        for (degrees, scale) in [(0.0, 1.0), (1.0, 1.0), (90.0, 2.0), (0.0, 0.5)] {
            let told = format!("{kind} at {degrees}, {scale}");
            let large = Thing::stack("large").sized(300.0, 300.0).painted(CARD);
            let holder = holder(kind).sized(40.0, 40.0).holding([large]);
            // It has no look of its own, and lies in something that is turned.
            let thing = Thing::stack("thing").sized(60.0, 60.0).holding([holder]);
            let thing = thing.at(400.0, 300.0);
            let thing = thing.placed(|place| (place.degrees, place.scale) = (degrees, scale));
            let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
            let mut harness = PageHarness::with(scene.holding([thing]), begins());
            let clips: Vec<_> = harness
                .quads()
                .into_iter()
                .filter(|quad| {
                    matches!(quad.content, QuadContent::Rect { color, .. }
                    if [color.r(), color.g(), color.b()] == CARD)
                })
                .map(|quad| quad.clip)
                .collect();
            assert_eq!(clips.len(), 1, "{told}");
            let (clip, side) = (clips[0], 42.0 * scale);
            assert!(
                clip.active && clip.width < side && clip.height < side,
                "{told}: {clip:?}"
            );
        }
    }
}

#[test]
fn what_grows_while_it_is_pale_is_as_pale_in_every_picture() {
    let words = |key: &str| Thing::line(key, TextRole::Label, "Fold");
    // What is pressed has a fill that blends otherwise, and lies in another holder.
    let card = |scale: f32, degrees: f32| {
        let button = Thing::button("go", Weight::Normal, "Call").sized(60.0, 40.0);
        let holder = Thing::stack("holder").holding([button.painted([7, 8, 9]), words("says")]);
        let card = Thing::stack("card").sized(100.0, 80.0).painted(CARD);
        let card = card.holding([holder]).at(400.0, 300.0).moving(300);
        let card = card.placed(|place| (place.scale, place.degrees) = (scale, degrees));
        let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
        scene.holding([card.styled(|style| style.opacity = 0.5)])
    };
    let mut harness = PageHarness::with(card(1.0, 0.0), begins());
    for (scale, degrees) in [(2.0, 0.0), (2.0, 90.0), (0.5, 90.0), (1.0, 0.0)] {
        harness.show(card(scale, degrees));
        let told = format!("to {scale}, {degrees}");
        let mut in_colours = 0;
        for millis in (0..600).step_by(10) {
            // Whoever has a picture of its own is drawn into that with all its colours.
            let is_whole = !harness.board.layer_bytes().is_empty();
            let pale = if is_whole { 1.0 } else { 0.5 };
            for colour in [CARD, [7, 8, 9]] {
                let seen = harness.drawn_in(colour).seen;
                assert!((seen - pale).abs() < 0.01, "{told}, {millis} ms: {seen}");
            }
            in_colours += usize::from(!is_whole);
            harness.advance(10);
        }
        // For as long as it is on its way, and no longer.
        assert!((29..=31).contains(&in_colours), "{told}: {in_colours}");
    }
}

#[test]
fn what_found_no_room_is_faded_as_a_whole_once_there_is_some() {
    let pale = |from: usize| {
        let things = (from..100).map(|at| {
            let card = Thing::stack(format!("card {at}")).sized(8.0, 8.0);
            let card = card.painted(CARD).at(100.0, 10.0 + at as f32 * 5.0);
            card.styled(|style| style.opacity = 0.5)
        });
        let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
        scene.holding(things)
    };
    let mut harness = PageHarness::with(pale(0), begins());
    for (from, wanted) in [(0, FADED), (50, 50), (20, FADED), (90, 10)] {
        harness.show(pale(from));
        let cards = harness.all_in(CARD);
        let as_a_whole = cards.iter().filter(|card| card.opacity == 0.5).count();
        assert_eq!((cards.len(), as_a_whole), (100 - from, wanted));
    }
}

/// All numbers it is drawn with.
fn numbers(quad: &Quad) -> [f32; 14] {
    let (to, clip) = (&quad.transform, &quad.clip);
    [
        quad.x,
        quad.y,
        quad.width,
        quad.height,
        quad.opacity,
        to.a,
        to.b,
        to.c,
        to.d,
        to.tx,
        to.ty,
        clip.x,
        clip.y,
        clip.width + clip.height,
    ]
}

/// Nothing is drawn without a number for its size or outside the page, which is in
/// the middle of the window.
#[track_caller]
fn is_sound(harness: &mut PageHarness, [left, top, width, height]: [f32; 4], what: &str) {
    for quad in harness.quads() {
        let numbers = numbers(&quad);
        let all_are = numbers.iter().all(|number| number.is_finite());
        assert!(all_are, "{what}: {numbers:?}");
        // Where a clip is that lies in the page, nothing beside it is seen.
        let clip = quad.clip;
        let is_cut = clip.active
            && clip.x >= left - 0.5
            && clip.y >= top - 0.5
            && clip.x + clip.width <= left + width + 0.5
            && clip.y + clip.height <= top + height + 0.5;
        let is_nothing = (matches!(quad.content, QuadContent::None) && quad.border.is_none())
            || (clip.active && clip.width.min(clip.height) <= 0.0);
        let is_within = quad.x >= left - 0.5
            && quad.y >= top - 0.5
            && quad.x + quad.width <= left + width + 0.5
            && quad.y + quad.height <= top + height + 0.5
            && quad.transform == lurq::node::transform::Transform2D::IDENTITY;
        assert!(is_cut || is_within || is_nothing, "{what}: {numbers:?}");
    }
}

/// What is at its place has no text that is too small to read.
#[track_caller]
fn is_readable(harness: &mut PageHarness, what: &str) {
    for quad in harness.quads() {
        if let QuadContent::Text { style, text, .. } = &quad.content
            && !text.is_empty()
        {
            let drawn = style.font_size * quad.transform.a.hypot(quad.transform.b);
            assert!(drawn >= 10.9, "{what}: a text of {drawn}");
        }
    }
}

#[test]
fn nothing_a_scene_can_say_breaks_the_page_or_leaves_it() {
    let place = [200.0, 150.0, 400.0, 300.0];
    for what in Wild::ALL {
        let begins = Begins {
            place: Some(place),
            ..begins()
        };
        let mut harness = PageHarness::with(Thing::row("before"), begins);
        for round in 0..6 {
            harness.show_page(wild(what, round));
            for _ in 0..4 {
                is_sound(&mut harness, place, &format!("{what:?} in round {round}"));
                harness.advance(70);
                // Wherever the pointer is, something is asked what lies there.
                for (x, y) in [(400.0, 300.0), (201.0, 151.0), (10.0, 10.0)] {
                    harness.press_at((x, y));
                }
            }
        }
        let behind = harness.behind.load(std::sync::atomic::Ordering::Relaxed);
        assert!(
            behind >= 24,
            "{what:?}: outside the page nothing is pressed"
        );
        // And the page after it is as any other.
        harness.show(crowd(1, true));
        let card = harness.drawn_in(CARD);
        card.is_at(200.0 + 350.0, 150.0 + 5.0);
    }
}

#[test]
fn a_scene_scaled_to_almost_nothing_has_no_text_too_small_to_read() {
    let mut harness = PageHarness::with(Thing::row("before"), begins());
    let whole = [0.0, 0.0, 800.0, 600.0];
    for (width, height) in [
        (800.0, 600.0),
        (4_000.0, 3_000.0),
        (16_384.0, 16_384.0),
        (1.0, 16_384.0),
        (1.0, 1.0),
    ] {
        harness.show_page(all_roles(width, height));
        let what = format!("{width} x {height}");
        is_sound(&mut harness, whole, &what);
        is_readable(&mut harness, &what);
    }
    // At a fifth each is still there to read.
    harness.show_page(all_roles(4_000.0, 3_000.0));
    assert_eq!(harness.read().len(), 8);
}

#[test]
fn as_many_things_as_there_can_be_are_at_their_places_in_the_end() {
    let count = MAX_PAGE_NODES - 1;
    let mut harness = PageHarness::with(Thing::row("before"), begins());
    harness.show_page(swarm(count, 0));
    harness.show_page(swarm(count, 1));
    harness.advance(50);
    harness.show_page(swarm(count, 2));
    harness.advance(1_000);
    let mut moved: Vec<_> = harness.quads().iter().map(numbers).collect();
    let mut fresh = PageHarness::with(Thing::row("before"), begins());
    fresh.show_page(swarm(count, 2));
    let mut at_once: Vec<_> = fresh.quads().iter().map(numbers).collect();
    assert!(moved.len() >= count);
    assert_eq!(moved.len(), at_once.len());
    for (one, other) in moved.iter_mut().zip(&mut at_once) {
        let off = one.iter().zip(other.iter()).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 0.1, "{one:?} {other:?}");
    }
}
