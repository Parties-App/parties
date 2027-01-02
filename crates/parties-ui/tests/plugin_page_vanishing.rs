//! What goes to nothing in a scene takes presses for as long as it is seen, and none
//! once it is not.

mod common;

use common::page::{Begins, PageHarness, pressed};
use parties_plugin_api::page::{Curve, Motion, Weight};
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
