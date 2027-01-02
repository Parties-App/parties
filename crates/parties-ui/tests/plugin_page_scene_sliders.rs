//! A slider in a scene is held as one outside of it, with the mouse and with a finger.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::moved,
};
use lurq::app::events::{MouseButton, TouchPhase};
use parties_plugin_api::page::{Action, Align, Justify};
use parties_ui::fixtures::plugin_pages::Thing;

const WINDOW: (u32, u32) = (400, 300);
/// So much of a slider of this length the thumb has to go.
const LONG: f32 = 216.0;
const WAY: f32 = 200.0;

fn begins(touch: bool) -> Begins {
    Begins {
        size: WINDOW,
        moving: true,
        touch,
        ..Begins::default()
    }
}

fn slider(value: f32) -> Thing {
    Thing::slider("it", "Raise", value, [0.0, 100.0, 1.0]).sized(LONG, 44.0)
}

/// A page that scrolls, with something as large as the window at its top and much of
/// nothing under that.
fn scrolled(first: Thing) -> PageHarness {
    let size = (WINDOW.0 as f32, WINDOW.1 as f32);
    let more = Thing::row("more").sized(size.0, 600.0);
    let page = Thing::scroll("root").filling().reaching();
    PageHarness::with(
        page.holding([first.sized(size.0, size.1), more]),
        begins(true),
    )
}

/// The same slider in the middle of the window, in a scene and in none.
fn both(value: f32) -> [PageHarness; 2] {
    let scene = Thing::scene("scene", WINDOW.0 as f32, WINDOW.1 as f32);
    let scene = scene.holding([slider(value).at(200.0, 150.0)]);
    let outside = Thing::stack("stack").styled(|style| {
        style.align = Align::Center;
        style.justify = Justify::Center;
    });
    [scrolled(scene), scrolled(outside.holding([slider(value)]))]
}

/// One that points and where: the first is down, the last is up.
fn points(harness: &mut PageHarness, by_finger: bool, along: &[(f32, f32)]) -> Vec<Action> {
    harness.acted();
    let at = |(x, y): (f32, f32)| (200.0 + x, 150.0 + y);
    let (first, last) = (at(along[0]), at(along[along.len() - 1]));
    if by_finger {
        let tree = &mut harness.tree;
        tree.finger(1, TouchPhase::Start, first.0, first.1, None);
    } else {
        harness.tree.mouse_move(first.0, first.1);
        harness.tree.mouse_down(first.0, first.1, MouseButton::Left);
    }
    harness.pass();
    for point in along[1..].iter().map(|point| at(*point)) {
        if by_finger {
            let tree = &mut harness.tree;
            tree.finger(1, TouchPhase::Move, point.0, point.1, None);
        } else {
            harness.tree.mouse_move(point.0, point.1);
        }
        harness.advance(20);
    }
    if by_finger {
        let tree = &mut harness.tree;
        tree.finger(1, TouchPhase::End, last.0, last.1, None);
    } else {
        harness.tree.mouse_up(last.0, last.1, MouseButton::Left);
    }
    harness.pass();
    harness.acted()
}

#[test]
fn it_is_held_as_outside_by_the_mouse_and_by_a_finger() {
    let ways: [(&str, &[(f32, f32)]); 5] = [
        ("only touched", &[(50.0, 0.0)]),
        ("along", &[(50.0, 0.0), (60.0, 0.0), (90.0, 2.0)]),
        ("back", &[(-20.0, 0.0), (-60.0, 0.0), (-20.0, 0.0)]),
        ("up", &[(50.0, 0.0), (50.0, -50.0), (50.0, -105.0)]),
        (
            "too far",
            &[(0.0, 0.0), (150.0, 0.0), (140.0, 0.0), (90.0, 0.0)],
        ),
    ];
    for (what, along) in ways {
        for by_finger in [true, false] {
            let [inside, outside] = both(20.0).map(|mut harness| {
                let acted = points(&mut harness, by_finger, along);
                let top = harness.bounds("more")[1];
                (acted, top, harness.focused())
            });
            assert_eq!(inside, outside, "{what}, by a finger: {by_finger}");
        }
    }
}

#[test]
fn a_finger_takes_it_along_from_where_its_thumb_is() {
    let [mut harness, _] = both(20.0);
    // Far from the thumb, and then a tenth of its way.
    let tenth = WAY / 10.0;
    assert_eq!(points(&mut harness, true, &[(60.0, 0.0)]), []);
    let acted = points(&mut harness, true, &[(60.0, 0.0), (60.0 + tenth, 0.0)]);
    assert_eq!(acted, [moved("it", 30.0)]);
    // A mouse brings it there.
    assert_eq!(
        points(&mut harness, false, &[(0.0, 0.0)]),
        [moved("it", 50.0)]
    );
}

fn scene(things: impl IntoIterator<Item = Thing>) -> Thing {
    let scene = Thing::scene("scene", 400.0, 300.0);
    scene.filling().reaching().holding(things)
}

#[test]
fn one_on_its_way_is_held_where_it_is_drawn() {
    let at = |x: f32| scene([slider(0.0).at(x, 150.0).moving(200)]);
    let mut harness = PageHarness::with(at(120.0), begins(false));
    harness.show(at(280.0));
    harness.play(100);
    // Its middle is half-way now.
    harness.tree.mouse_down(200.0, 150.0, MouseButton::Left);
    harness.pass();
    assert_eq!(harness.acted(), [moved("it", 50.0)]);
}

#[test]
fn in_a_scene_that_is_drawn_for_the_first_time_all_is_at_its_place() {
    let page = |holder: Thing, x: f32| {
        let scene = scene([slider(0.0).at(x, 150.0).moving(200)]);
        let holder = holder.filling().reaching().holding([scene]);
        Thing::column("root").filling().reaching().holding([holder])
    };
    let holders = [
        ("of another kind", Thing::stack("holder")),
        ("another one", Thing::column("another")),
    ];
    for (what, holder) in holders {
        let before = page(Thing::column("holder"), 120.0);
        let mut harness = PageHarness::with(before, begins(false));
        let had = harness.node("scene");
        harness.show(page(holder, 280.0));
        assert_ne!(harness.node("scene"), had, "the toolkit has another one");
        harness.play(100);
        // It did not see where the slider was, and has it where it is to be.
        harness.tree.mouse_down(280.0, 150.0, MouseButton::Left);
        harness.pass();
        assert_eq!(harness.acted(), [moved("it", 50.0)], "{what}");
    }
}
