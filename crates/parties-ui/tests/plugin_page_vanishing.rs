//! What goes to nothing in a scene or comes from there takes presses for as long as it
//! is seen, and none before and after that.

mod common;

use std::time::Duration;

use common::{
    dice::Dice,
    page::{Begins, PageHarness, pressed},
    scene::Drawn,
};
use lurq::app::events::MouseButton;
use parties_plugin_api::page::{Action, Color, Curve, Entrance, Motion, Placement, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

const RED: [u8; 3] = [200, 10, 10];
const MIDDLE: (f32, f32) = (200.0, 150.0);

fn begins() -> Begins {
    Begins {
        size: (400, 300),
        moving: true,
        ..Begins::default()
    }
}

/// A button this large in its own measure, and one under it that is as large as the
/// scene.
fn over_another(scale: f32, motion: Option<Motion>) -> Thing {
    let whole = |key: &str, width, height| {
        let button = Thing::button(key, Weight::Normal, "");
        button.sized(width, height).at(MIDDLE.0, MIDDLE.1)
    };
    let under = whole("under", 400.0, 300.0);
    let go = whole("go", 200.0, 200.0).painted(RED);
    let go = go.placed(|place| place.scale = scale);
    let go = go.styled(|style| style.motion = motion);
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    scene.holding([under, go])
}

fn in_ms(ms: u16) -> Option<Motion> {
    let (delay_ms, curve) = (0, Curve::Linear);
    Some(Motion {
        ms,
        delay_ms,
        curve,
    })
}

#[test]
fn what_goes_to_nothing_is_pressed_until_it_is_there() {
    let mut harness = PageHarness::with(over_another(1.0, in_ms(1_000)), begins());
    harness.show(over_another(0.0, in_ms(1_000)));
    harness.play(200);
    harness.press_at(MIDDLE);
    assert_eq!(harness.acted(), [pressed("go")]);
    // Half as large, it is 100 wide.
    harness.play(300);
    harness.press_at((MIDDLE.0 + 40.0, MIDDLE.1));
    harness.press_at((MIDDLE.0 + 60.0, MIDDLE.1));
    assert_eq!(harness.acted(), [pressed("go"), pressed("under")]);
    // It arrives, and nothing else happens.
    harness.play(510);
    harness.press_at(MIDDLE);
    harness.press_at((40.0, 40.0));
    assert_eq!(harness.acted(), [pressed("under"), pressed("under")]);

    // And back again from nothing.
    harness.show(over_another(1.0, in_ms(1_000)));
    harness.play(500);
    harness.press_at((MIDDLE.0 + 40.0, MIDDLE.1));
    assert_eq!(harness.acted(), [pressed("go")]);

    // At once, in the same picture.
    harness.show(over_another(0.0, None));
    harness.press_at(MIDDLE);
    assert_eq!(harness.acted(), [pressed("under")]);
}

#[test]
fn the_last_of_what_goes_to_nothing_is_not_pressed_from_far_away() {
    for size in [(400, 300), (120, 90), (40, 30)] {
        let begins = Begins { size, ..begins() };
        let mut harness = PageHarness::with(over_another(1.0, in_ms(1_000)), begins);
        harness.show(over_another(0.0, in_ms(1_000)));
        harness.play(980);
        let far = (size.0 as f32 * 0.9, size.1 as f32 * 0.1);
        for left in (0..=20).rev() {
            harness.press_at(far);
            assert_eq!(
                harness.acted(),
                [pressed("under")],
                "{size:?}, {left} ms before it is there"
            );
            harness.advance(1);
        }
    }
}

#[test]
fn nor_is_it_when_the_window_gets_small_on_the_way() {
    for left in [3, 10, 40] {
        let begins = Begins {
            size: (1_600, 1_200),
            ..begins()
        };
        let mut harness = PageHarness::with(over_another(1.0, in_ms(1_000)), begins);
        harness.show(over_another(0.0, in_ms(1_000)));
        harness.play(1_000 - left);
        harness.tree.resize(100, 75);
        harness.pass();
        for gone_by in 0..left + 5 {
            harness.press_at((70.0, 55.0));
            let told = format!("{left} ms before it is there, and {gone_by} later");
            assert_eq!(harness.acted(), [pressed("under")], "{told}");
            harness.advance(1);
        }
    }
}

#[test]
fn nor_when_the_window_has_drawn_it_smaller_and_the_page_had_no_turn_yet() {
    let begins = Begins {
        size: (190, 143),
        ..begins()
    };
    let mut harness = PageHarness::with(over_another(1.0, in_ms(1_000)), begins);
    harness.show(over_another(0.0, in_ms(1_000)));
    harness.play(990);
    for millis in 1..20 {
        let clock = harness.clock() + Duration::from_millis(millis);
        harness.tree.set_animation_clock(Some(clock));
        harness.tree.pass_headless(&mut harness.app);
        harness.tree.mouse_move(150.0, 110.0);
        harness.tree.mouse_down(150.0, 110.0, MouseButton::Left);
        harness.tree.mouse_up(150.0, 110.0, MouseButton::Left);
        assert_eq!(harness.acted(), [pressed("under")], "{millis} ms later");
    }
}

/// Something of scale 0 is a point that is drawn: as small in a window that grew while it
/// was on its way, before that or after it as in one that was as large from the beginning.
#[test]
fn what_stays_nothing_is_as_small_as_ever_in_a_window_of_another_size() {
    let page = |x: f32| {
        let go = Thing::stack("go").sized(400.0, 300.0).painted(RED);
        let go = go.placed(|place| (place.x, place.y, place.scale) = (x, 150.0, 0.0));
        let go = go.styled(|style| style.motion = in_ms(1_000));
        let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
        scene.holding([go])
    };
    let (small, large) = ((200, 150), (800, 600));
    let width = |harness: &mut PageHarness| harness.drawn_in(RED).width;
    for (from, to) in [(small, large), (large, small)] {
        let begins = |size| Begins { size, ..begins() };
        let mut fresh = PageHarness::with(page(300.0), begins(to));
        let wanted = width(&mut fresh);
        // It is on its way from 100 ms on.
        for after in [0, 110, 600, 1_050, 1_300] {
            let mut harness = PageHarness::with(page(100.0), begins(from));
            for millis in (0..3_000).step_by(10) {
                if millis == after {
                    harness.tree.resize(to.0, to.1);
                    harness.pass();
                }
                if millis == 100 {
                    harness.show(page(300.0));
                }
                harness.advance(10);
            }
            let is = width(&mut harness);
            let told = format!("{from:?} to {to:?} after {after}: {is}, and {wanted}");
            assert!((is - wanted).abs() < 0.01, "{told}");
        }
    }
}

/// From nothing, at the upper side of the scene.
const NOTHING: Placement = Placement {
    x: MIDDLE.0,
    y: 0.0,
    degrees: 0.0,
    scale: 0.0,
    above: 0,
};

fn from_nothing(card: Thing, delay_ms: u16) -> Thing {
    let card = card.goes(Motion {
        ms: 220,
        delay_ms,
        curve: Curve::Settle,
    });
    card.styled(|style| {
        style.entrance = Some(Entrance {
            place: Some(NOTHING),
            opacity: 1.0,
        });
    })
}

/// A scene with a button and with these things over it. In the windows in which the
/// scene is a little less than half as large, the button is drawn where the things are
/// laid out: that is in the middle of the scene as if it was not scaled.
fn with(things: impl IntoIterator<Item = Thing>) -> Thing {
    let under = Thing::button("under", Weight::Normal, "").sized(100.0, 80.0);
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    let all = std::iter::once(under.at(UNDER.0, UNDER.1)).chain(things);
    scene.holding(all.collect::<Vec<_>>())
}

const UNDER: (f32, f32) = (330.0, 245.0);

/// Windows in which the scene is drawn larger than it is laid out, and ever smaller.
const SIZES: [(u32, u32); 7] = [
    (800, 600),
    (400, 300),
    (240, 180),
    (190, 143),
    (180, 135),
    (120, 90),
    (40, 30),
];

fn in_window(size: (u32, u32), point: (f32, f32)) -> (f32, f32) {
    let scale = (size.0 as f32 / 400.0).min(size.1 as f32 / 300.0);
    (point.0 * scale, point.1 * scale)
}

#[test]
fn what_waits_to_come_from_nothing_takes_no_press() {
    for size in SIZES {
        let begins = Begins { size, ..begins() };
        let mut harness = PageHarness::with(with([]), begins);
        let go = Thing::button("go", Weight::Normal, "").sized(400.0, 300.0);
        harness.show(with([from_nothing(go.at(MIDDLE.0, MIDDLE.1), 2_000)]));
        // The last is where it waits.
        let points = [
            (0.5, 0.5),
            (0.79, 0.77),
            (0.1, 0.9),
            (0.9, 0.1),
            (0.5, 0.0003),
        ];
        for _ in 0..19 {
            for (x, y) in points {
                harness.press_at((size.0 as f32 * x, size.1 as f32 * y));
                let acted = harness.acted();
                assert!(!acted.contains(&pressed("go")), "{size:?} at {x} {y}");
            }
            harness.play(100);
        }
        // It is pressed once it is there, over the other.
        harness.play(400);
        harness.press_at(in_window(size, MIDDLE));
        assert_eq!(harness.acted(), [pressed("go")], "{size:?}");
    }
}

#[test]
fn what_is_dealt_from_nothing_is_not_in_the_way_of_what_is_seen() {
    // In the smallest a button is as large as it takes to be pressed, and covers others.
    for size in &SIZES[..6] {
        let size = *size;
        let begins = Begins { size, ..begins() };
        let mut harness = PageHarness::with(with([]), begins);
        let cards = (0..12).map(|at| {
            let card = Thing::button(format!("card {at}"), Weight::Normal, "");
            let card = card
                .sized(150.0, 120.0)
                .at(20.0 + 30.0 * f32::from(at), 40.0);
            from_nothing(card, at * 70)
        });
        harness.show(with(cards));
        // None of them is ever drawn over the button, and all are laid out there.
        for millis in (0..1_200).step_by(10) {
            harness.press_at(in_window(size, UNDER));
            assert_eq!(harness.acted(), [pressed("under")], "{size:?}, {millis} ms");
            harness.advance(10);
        }
        harness.press_at(in_window(size, (390.0, 40.0)));
        assert_eq!(harness.acted(), [pressed("card 11")], "{size:?}");
    }
}

/// The lines around the buttons by which they are found: a pointer over one does not
/// change that.
const LINES: [[u8; 3]; 4] = [[200, 10, 10], [10, 200, 10], [10, 10, 200], [200, 200, 10]];
const SEEDS: u64 = 150;

fn place_at_random(dice: &mut Dice) -> Placement {
    Placement {
        x: 20.0 * dice.next(21) as f32,
        y: 20.0 * dice.next(16) as f32,
        degrees: 0.0,
        scale: dice.one_of(&[0.0, 0.0, 0.0, 0.3, 1.0, 1.5]),
        above: 0,
    }
}

/// Some of four buttons, each at random, on their way from or to nothing or there.
fn buttons_at_random(dice: &mut Dice) -> Thing {
    let mut buttons = Vec::new();
    for (at, [r, g, b]) in LINES.into_iter().enumerate() {
        if dice.next(4) == 0 {
            continue;
        }
        let side = |dice: &mut Dice| dice.one_of(&[100.0, 250.0, 400.0]);
        let button = Thing::button(format!("{at}"), Weight::Normal, "");
        let button = button.sized(side(dice), side(dice));
        let (place, from) = (place_at_random(dice), place_at_random(dice));
        let motion = Motion {
            ms: dice.one_of(&[50, 200, 400]),
            delay_ms: dice.one_of(&[0, 0, 100, 300]),
            curve: dice.one_of(&[Curve::Linear, Curve::Smooth, Curve::Settle]),
        };
        let (moves, comes) = (dice.next(5) > 0, dice.next(2) == 0);
        buttons.push(button.styled(|style| {
            style.border = Some(Color::Rgba([r, g, b, 255]));
            style.place = Some(place);
            style.motion = moves.then_some(motion);
            style.entrance = comes.then_some(Entrance {
                place: Some(from),
                opacity: 1.0,
            });
        }));
    }
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    scene.holding(buttons)
}

/// Who is to hear a press there, by what is drawn. `None` at an edge.
fn seen_at(harness: &mut PageHarness, (x, y): (f32, f32)) -> Option<Vec<Action>> {
    let mut on_top = Vec::new();
    for quad in harness.quads() {
        let Some(line) = quad.border.as_ref().and_then(|border| border.top) else {
            continue;
        };
        let line = [line.color.r(), line.color.g(), line.color.b()];
        let Some(at) = LINES.iter().position(|one| *one == line) else {
            continue;
        };
        let drawn = Drawn::of(&quad);
        let across = (x - drawn.x).abs() - drawn.width / 2.0;
        let beside = across.max((y - drawn.y).abs() - drawn.height / 2.0);
        if beside.abs() < 1.5 {
            return None;
        }
        if beside < 0.0 {
            on_top = vec![pressed(&format!("{at}"))];
        }
    }
    Some(on_top)
}

#[test]
fn whatever_comes_and_goes_a_press_is_for_what_is_seen_there() {
    let (mut heard, mut unheard) = (0, 0);
    for seed in 1..=SEEDS {
        let mut dice = Dice::new(seed);
        let size = dice.one_of(&[(800, 600), (190, 143), (180, 135), (160, 120), (300, 130)]);
        let begins = Begins { size, ..begins() };
        let mut harness = PageHarness::with(buttons_at_random(&mut dice), begins);
        for page in 0..6 {
            harness.show(buttons_at_random(&mut dice));
            for picture in 0..8 {
                let x = (dice.next(size.0 as usize - 1) + 1) as f32;
                let y = (dice.next(size.1 as usize - 1) + 1) as f32;
                if let Some(wanted) = seen_at(&mut harness, (x, y)) {
                    harness.acted();
                    harness.press_at((x, y));
                    let told = format!("seed {seed}, page {page}, {picture}: {size:?} at {x} {y}");
                    assert_eq!(harness.acted(), wanted, "{told}");
                    *(if wanted.is_empty() {
                        &mut unheard
                    } else {
                        &mut heard
                    }) += 1;
                }
                harness.advance(dice.one_of(&[1, 10, 30, 90]));
            }
        }
    }
    assert!(heard > 500 && unheard > 500, "{heard} and {unheard}");
}
