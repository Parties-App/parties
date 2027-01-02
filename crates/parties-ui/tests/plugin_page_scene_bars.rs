//! What scrolls in a scene: its bar is pulled where it is drawn, and nowhere else.

mod common;

use common::{
    page::{Begins, PageHarness},
    scene::Drawn,
};
use lurq::{app::events::MouseButton, layout::quad::Quad};
use parties_plugin_api::page::{Axis, Element, Justify};
use parties_ui::fixtures::plugin_pages::Thing;

const LINE: [u8; 3] = [9, 8, 7];
/// Of what is seen, and of all.
const SEEN: f32 = 100.0;
const ALL: f32 = 400.0;

/// What scrolls in a scene of 400 by 300 that is drawn twice as large.
fn scrolled(axis: Axis, degrees: f32, x: f32) -> Thing {
    padded(axis, (degrees, x), [0.0; 4])
}

/// The same with a padding at its top, its right, its bottom and its left.
fn padded(axis: Axis, (degrees, x): (f32, f32), padding: [f32; 4]) -> Thing {
    let (wide, high) = match axis {
        Axis::Horizontal => (ALL, 20.0),
        Axis::Vertical => (20.0, ALL),
    };
    let long = Thing::row("long").sized(wide, high).painted(LINE);
    let list = Thing::scroll("list").sized(SEEN, SEEN).holding([long]);
    let list = list.changed(|element| {
        if let Element::Scroll(scroll) = element {
            scroll.axis = axis;
        }
    });
    let list = list.styled(|style| {
        let sides = &mut style.padding;
        [sides.top, sides.right, sides.bottom, sides.left] = padding;
    });
    let list = list.at(x, 150.0).moving(1_000).placed(|place| {
        place.degrees = degrees;
    });
    let scene = Thing::scene("scene", 400.0, 300.0);
    scene.filling().reaching().holding([list])
}

fn shows(page: Thing) -> PageHarness {
    let begins = Begins {
        size: (800, 600),
        moving: true,
        ..Begins::default()
    };
    PageHarness::with(page, begins)
}

/// The thumbs as they are drawn: nothing else here is so thin.
fn thumbs(harness: &mut PageHarness) -> Vec<Drawn> {
    let quads = harness.quads();
    let is_thin = |quad: &&Quad| {
        let (wide, high) = (quad.width, quad.height);
        wide.min(high) < 15.0 && wide.max(high) > 15.0
    };
    quads.iter().filter(is_thin).map(Drawn::of).collect()
}

#[track_caller]
fn thumb(harness: &mut PageHarness) -> Drawn {
    let all = thumbs(harness);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0]
}

/// How far it is scrolled, in pixels of the scene.
fn scrolled_by(harness: &mut PageHarness, at_first: Drawn) -> f32 {
    let now = harness.drawn_in(LINE);
    (now.x - at_first.x).hypot(now.y - at_first.y) / now.scale
}

#[test]
fn it_is_pulled_where_it_is_drawn() {
    for axis in [Axis::Vertical, Axis::Horizontal] {
        for (degrees, along) in [(0.0_f32, 1.0), (90.0, 1.0), (180.0, 1.0)] {
            let mut harness = shows(scrolled(axis, degrees, 300.0));
            let (at_first, begun) = (harness.drawn_in(LINE), thumb(&mut harness));
            let way = match axis {
                Axis::Horizontal => degrees,
                Axis::Vertical => degrees + 90.0,
            };
            let (y, x) = way.to_radians().sin_cos();
            // Half of what is seen, along it: that is half of all.
            let far = SEEN * along;
            harness.tree.mouse_move(begun.x, begun.y);
            harness.tree.mouse_down(begun.x, begun.y, MouseButton::Left);
            harness.pass();
            assert!(scrolled_by(&mut harness, at_first) < 0.5, "it is only held");
            harness
                .tree
                .mouse_move(begun.x + x * far, begun.y + y * far);
            harness.pass();
            let by = scrolled_by(&mut harness, at_first);
            assert!((by - ALL / 2.0).abs() < 12.0, "{axis:?} {degrees}: {by}");
            // The thumb is under the pointer, in the same picture.
            let now = thumb(&mut harness);
            assert!(
                (now.x - begun.x - x * far).abs() < 1.5,
                "{axis:?} {degrees}: {now:?}"
            );
            assert!(
                (now.y - begun.y - y * far).abs() < 1.5,
                "{axis:?} {degrees}: {now:?}"
            );
            harness.let_go((begun.x + x * far, begun.y + y * far));
            harness.tree.mouse_move(begun.x, begun.y);
            harness.pass();
            assert_eq!(scrolled_by(&mut harness, at_first), by);
        }
    }
}

#[test]
fn behind_a_padding_it_is_where_the_scroll_ends_and_is_pulled_there() {
    for axis in [Axis::Vertical, Axis::Horizontal] {
        let mut harness = shows(padded(axis, (0.0, 200.0), [5.0, 12.0, 18.0, 25.0]));
        let (at_first, begun) = (harness.drawn_in(LINE), thumb(&mut harness));
        // Twice as large, the scroll ends 100 from its middle.
        let (off, along) = match axis {
            Axis::Vertical => (400.0 + SEEN - begun.x, begun.y - 300.0 + SEEN),
            Axis::Horizontal => (300.0 + SEEN - begun.y, begun.x - 400.0 + SEEN),
        };
        let long = begun.width.max(begun.height);
        assert!((0.0..20.0).contains(&off), "{axis:?}: {begun:?}");
        assert!((along - long / 2.0).abs() < 20.0, "{axis:?}: {begun:?}");
        let (x, y) = match axis {
            Axis::Vertical => (0.0, 60.0),
            Axis::Horizontal => (60.0, 0.0),
        };
        harness.tree.mouse_move(begun.x, begun.y);
        harness.tree.mouse_down(begun.x, begun.y, MouseButton::Left);
        harness.pass();
        harness.tree.mouse_move(begun.x + x, begun.y + y);
        harness.pass();
        let now = thumb(&mut harness);
        assert!((now.x - begun.x - x).abs() < 1.5, "{axis:?}: {now:?}");
        assert!((now.y - begun.y - y).abs() < 1.5, "{axis:?}: {now:?}");
        assert!(scrolled_by(&mut harness, at_first) > 60.0, "{axis:?}");
        harness.let_go((begun.x + x, begun.y + y));
    }
}

#[test]
fn beside_its_thumb_it_goes_on_by_what_is_seen() {
    let mut harness = shows(scrolled(Axis::Vertical, 0.0, 300.0));
    let (at_first, begun) = (harness.drawn_in(LINE), thumb(&mut harness));
    harness.press_at((begun.x, begun.y + SEEN));
    assert!((scrolled_by(&mut harness, at_first) - SEEN).abs() < 0.5);
    harness.press_at((begun.x, begun.y));
    assert!(scrolled_by(&mut harness, at_first) < 0.5);
}

#[test]
fn it_is_not_pulled_where_it_is_only_laid_out() {
    let mut harness = shows(scrolled(Axis::Vertical, 0.0, 300.0));
    let at_first = harness.drawn_in(LINE);
    let [x, y, width, height] = harness.bounds("list");
    // All along its right side, where the toolkit has the bar of its own.
    for off in 1..12 {
        let x = x + width - off as f32;
        harness.tree.mouse_move(x, y + 5.0);
        harness.tree.mouse_down(x, y + 5.0, MouseButton::Left);
        harness.pass();
        harness.tree.mouse_move(x, y + height);
        harness.pass();
        harness.let_go((x, y + height));
        assert_eq!(scrolled_by(&mut harness, at_first), 0.0, "{off}");
    }
}

#[test]
fn it_goes_along_with_what_it_scrolls_and_with_what_is_in_it() {
    let mut harness = shows(scrolled(Axis::Vertical, 0.0, 100.0));
    let begun = thumb(&mut harness);
    harness.show(scrolled(Axis::Vertical, 0.0, 300.0));
    harness.play(500);
    let half = thumb(&mut harness);
    assert!((half.x - begun.x - 200.0).abs() < 1.0, "{half:?}");
    // It is pulled there, too.
    let at_first = harness.drawn_in(LINE);
    harness.press_at((half.x, half.y + SEEN));
    assert!((scrolled_by(&mut harness, at_first) - SEEN).abs() < 0.5);

    // What is all seen has none.
    let all_seen = Thing::scroll("list").sized(SEEN, SEEN).at(300.0, 150.0);
    let short = Thing::row("long").sized(20.0, 50.0).painted(LINE);
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    harness.show(scene.holding([all_seen.holding([short])]));
    assert_eq!(thumbs(&mut harness), []);
}

#[test]
fn it_takes_no_room_of_what_is_scrolled() {
    // As large as its scene, and that as large as the window.
    let list = |long: f32| {
        let lines = ["one", "two"].map(|key| Thing::row(key).sized(20.0, long).painted(LINE));
        let list = Thing::scroll("list").sized(400.0, 300.0).holding(lines);
        list.gap(10.0)
            .styled(|style| style.justify = Justify::Between)
    };
    let begins = || Begins {
        size: (400, 300),
        ..Begins::default()
    };
    for long in [100.0, 200.0] {
        let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
        let inside = scene.holding([list(long).at(200.0, 150.0)]);
        let outside = Thing::stack("root").holding([list(long)]);
        let [inside, outside] = [inside, outside].map(|page| {
            let mut harness = PageHarness::with(page, begins());
            harness.all_in(LINE)
        });
        assert_eq!(inside.len(), 2);
        for (one, other) in inside.iter().zip(&outside) {
            assert!((one.y - other.y).abs() < 0.1, "{long}: {one:?} {other:?}");
        }
    }
}
