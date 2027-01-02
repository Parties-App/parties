//! What is said of a button or a field that lies in something that lies in a scene: it
//! stands where that is drawn, whatever moves or grows.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::PHRASE,
};
use parties_ui::fixtures::plugin_pages::Thing;

/// The sign and the field, each alone.
const SAID_OF: [&str; 2] = ["sign", "field"];

fn said_of(what: &str) -> Thing {
    let thing = if what == "sign" {
        Thing::sign(what, "close", "Remove")
    } else {
        Thing::field(what, "Name", "")
    };
    thing.sized(100.0, 30.0)
}

/// A scene of 400 by 300 in a window in which it is twice as large, and in it this.
fn twice(seat: Thing) -> PageHarness {
    let begins = Begins {
        size: (800, 600),
        moving: true,
        ..Begins::default()
    };
    PageHarness::with(scene(seat), begins)
}

fn scene(seat: Thing) -> Thing {
    let scene = Thing::scene("scene", 400.0, 300.0);
    scene.filling().reaching().holding([seat])
}

/// Has the client say something of it.
fn begins(harness: &mut PageHarness, what: &str) {
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some(what));
    if what == "field" {
        harness.pastes(PHRASE);
    }
}

/// Where what is said of it is at its side: a hint at its middle, a note at its left.
fn stands(harness: &mut PageHarness, what: &str) -> Option<f32> {
    let [x, _, width, _] = harness.drawn_over()?;
    Some(if what == "sign" { x + width / 2.0 } else { x })
}

#[track_caller]
fn is_at(harness: &mut PageHarness, what: &str, wanted: f32) {
    let stands = stands(harness, what).unwrap_or_else(|| panic!("nothing is said of the {what}"));
    assert!((stands - wanted).abs() < 1.0, "{what}: {stands}");
}

#[test]
fn what_is_said_of_something_in_a_thing_goes_with_the_thing() {
    for what in SAID_OF {
        // From the left of the seat to the middle of the sign.
        let off = if what == "sign" { 50.0 } else { 0.0 };
        let seat = |x: f32| {
            let seat = Thing::row("seat").holding([said_of(what)]);
            seat.sized(100.0, 40.0).at(x, 150.0).moving(300)
        };
        let mut harness = twice(seat(100.0));
        begins(&mut harness, what);
        is_at(&mut harness, what, (50.0 + off) * 2.0);
        harness.show(scene(seat(300.0)));
        for _ in 0..29 {
            assert_eq!(stands(&mut harness, what), None, "the {what} is on its way");
            harness.advance(10);
        }
        harness.play(20);
        is_at(&mut harness, what, (250.0 + off) * 2.0);

        // At once as well, and again after that.
        for x in [200.0, 120.0] {
            harness.show(scene(seat(x).styled(|style| style.motion = None)));
            is_at(&mut harness, what, (x - 50.0 + off) * 2.0);
        }
    }
}

#[test]
fn what_is_said_of_something_goes_with_it_when_it_lies_elsewhere_in_its_thing() {
    for what in SAID_OF {
        let off = if what == "sign" { 50.0 } else { 0.0 };
        let seat = |beside: f32| {
            let beside = Thing::row("beside").sized(beside, 10.0);
            let seat = Thing::row("seat").holding([beside, said_of(what)]);
            seat.sized(300.0, 40.0).at(200.0, 150.0)
        };
        let mut harness = twice(seat(20.0));
        begins(&mut harness, what);
        is_at(&mut harness, what, (70.0 + off) * 2.0);
        // In the same picture.
        harness.show(scene(seat(150.0)));
        is_at(&mut harness, what, (200.0 + off) * 2.0);
    }
}

#[test]
fn nothing_is_said_of_what_has_no_size() {
    let seat = |scale: f32| {
        let seat = Thing::row("seat")
            .holding([said_of("sign")])
            .at(200.0, 150.0);
        seat.placed(|place| place.scale = scale)
    };
    let mut harness = twice(seat(1.0));
    begins(&mut harness, "sign");
    is_at(&mut harness, "sign", 400.0);
    harness.show(scene(seat(0.0)));
    assert_eq!(stands(&mut harness, "sign"), None);
    harness.show(scene(seat(1.0)));
    is_at(&mut harness, "sign", 400.0);
}
