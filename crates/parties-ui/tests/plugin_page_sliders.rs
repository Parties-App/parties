//! The sliders of a page: where they stand, what moves them, and what the page
//! says of them while a person has hold of one.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::moved,
};
use lurq::node::CursorIcon;
use parties_plugin_api::page::{Action, Element, Slider};
use parties_ui::{
    fixtures::plugin_pages::Thing,
    theme::{LightId, Tokens},
};

/// Of the poker table: from 20 to 100.
const RAISE: [f32; 3] = [20.0, 100.0, 20.0];

fn page(value: f32, places: [f32; 3]) -> Thing {
    Thing::column("root").holding([Thing::slider("it", "Raise", value, places)])
}

fn changed(thing: Thing, change: impl FnOnce(&mut Slider)) -> Thing {
    thing.changed(|element| {
        if let Element::Slider(slider) = element {
            change(slider);
        }
    })
}

fn off(value: f32) -> Thing {
    let slider = Thing::slider("it", "Raise", value, RAISE);
    Thing::column("root").holding([changed(slider, |slider| slider.enabled = false)])
}

/// How far along its length a value of [`RAISE`] is.
fn part(value: f32) -> f32 {
    (value - 20.0) / 80.0
}

fn assert_stands(harness: &mut PageHarness, value: f32) {
    let stands = harness.stands("it");
    assert!(
        (stands - part(value)).abs() < 1e-5,
        "{stands} is not {value}"
    );
}

#[test]
fn a_drag_goes_from_place_to_place_and_tells_each_once() {
    let mut harness = PageHarness::new(page(20.0, RAISE));
    harness.grips("it", 0.0);
    for at in [0.05, 0.2, 0.24, 0.3, 0.55, 0.9, 1.0, 1.0] {
        harness.drags("it", at);
    }
    harness.drops("it", 1.0);
    let told = [40.0, 60.0, 100.0].map(|value| moved("it", value));
    // 0.3 and 0.24 are next to 40, 0.55 to 60; 0.9 is next to 100.
    assert_eq!(harness.acted(), told);
    assert_stands(&mut harness, 100.0);
}

#[test]
fn a_press_goes_there_and_the_keys_go_from_place_to_place() {
    let mut harness = PageHarness::new(page(20.0, [20.0, 90.0, 20.0]));
    harness.click("it");
    // The middle is 55.
    assert_eq!(harness.acted(), [moved("it", 60.0)]);
    assert_eq!(harness.focused().as_deref(), Some("it"));
    let keys = [
        ("ArrowRight", 80.0),
        ("ArrowUp", 90.0),
        ("ArrowLeft", 80.0),
        ("ArrowDown", 60.0),
        ("PageUp", 80.0),
        ("PageDown", 60.0),
        ("End", 90.0),
        ("Home", 20.0),
    ];
    for (key, value) in keys {
        harness.key(key);
        assert_eq!(harness.acted(), [moved("it", value)], "{key}");
    }
    // There is nothing before the first place.
    harness.key("ArrowLeft");
    assert_eq!(harness.acted(), []);
}

#[test]
fn a_value_between_two_places_is_shown_where_it_is_until_it_is_moved() {
    let mut harness = PageHarness::new(page(33.0, RAISE));
    assert_stands(&mut harness, 33.0);
    harness.grips("it", part(33.0));
    harness.drops("it", part(33.0));
    assert_eq!(harness.acted(), []);
    assert_stands(&mut harness, 33.0);
    harness.key("ArrowRight");
    assert_eq!(harness.acted(), [moved("it", 40.0)]);
    assert_stands(&mut harness, 40.0);
}

#[test]
fn a_page_does_not_pull_away_what_a_person_holds_and_counts_afterwards() {
    let mut harness = PageHarness::new(page(20.0, RAISE));
    harness.grips("it", 0.0);
    harness.drags("it", part(60.0));
    for value in [100.0, 40.0] {
        harness.show(page(value, RAISE));
        assert_stands(&mut harness, 60.0);
    }
    harness.drags("it", part(80.0));
    harness.acted();
    harness.drops("it", part(80.0));
    // What the page said last, on its own, is there now.
    assert_stands(&mut harness, 40.0);
    assert_eq!(harness.acted(), []);
}

#[test]
fn late_echoes_of_a_drag_move_nothing() {
    let mut harness = PageHarness::new(page(20.0, RAISE));
    harness.grips("it", 0.0);
    for value in [40.0, 60.0, 80.0] {
        harness.drags("it", part(value));
    }
    harness.show(page(40.0, RAISE));
    harness.drops("it", part(80.0));
    assert_stands(&mut harness, 80.0);
    for value in [60.0, 80.0] {
        harness.show(page(value, RAISE));
        assert_stands(&mut harness, 80.0);
    }
    // A word of its own, as of a button "Least".
    harness.show(page(20.0, RAISE));
    assert_stands(&mut harness, 20.0);
}

#[test]
fn a_place_the_drag_went_over_long_ago_is_the_pages_own_word() {
    let mut harness = PageHarness::new(page(20.0, RAISE));
    harness.grips("it", 0.0);
    for value in [40.0, 60.0, 80.0] {
        harness.drags("it", part(value));
    }
    harness.drops("it", part(80.0));
    harness.advance(1_001);
    // The button "Half" of the page was pressed, which was not told the slider.
    harness.show(page(40.0, RAISE));
    assert_stands(&mut harness, 40.0);
}

#[test]
fn an_echo_that_waits_to_be_drawn_gives_way_to_where_it_is_moved_meanwhile() {
    let mut harness = PageHarness::new(page(60.0, RAISE));
    harness.key("Tab");
    harness.key("ArrowRight");
    // The page went its own way, and then an echo of before that comes.
    harness.show(page(20.0, RAISE));
    harness.put(page(80.0, RAISE));
    harness.stroke("ArrowRight");
    harness.pass();
    assert_stands(&mut harness, 40.0);
}

#[test]
fn other_ends_hold_what_is_still_between_them() {
    let mut harness = PageHarness::new(page(60.0, RAISE));
    harness.key("Tab");
    harness.key("ArrowRight");
    assert_eq!(harness.acted(), [moved("it", 80.0)]);
    // The page knows nothing of that yet, but what it allows is another.
    harness.show(page(60.0, [20.0, 180.0, 20.0]));
    assert!((harness.stands("it") - 60.0 / 160.0).abs() < 1e-5);
    harness.key("ArrowRight");
    assert_eq!(harness.acted(), [moved("it", 100.0)]);
    harness.show(page(40.0, [20.0, 60.0, 20.0]));
    assert!((harness.stands("it") - 0.5).abs() < 1e-5);
    // 40 was there already, and where the person had it is no place any more.
    harness.key("End");
    harness.show(page(40.0, [20.0, 50.0, 20.0]));
    assert!((harness.stands("it") - 20.0 / 30.0).abs() < 1e-5);
}

#[test]
fn what_is_off_cannot_be_moved_also_in_the_middle_of_a_drag() {
    let mut harness = PageHarness::new(off(40.0));
    harness.click("it");
    harness.grips("it", 0.9);
    harness.drops("it", 0.9);
    harness.key("Tab");
    assert_eq!(harness.focused(), None);
    assert_eq!(harness.acted(), []);
    assert_stands(&mut harness, 40.0);
    let (x, y) = harness.middle("it");
    harness.tree.mouse_move(x, y);
    assert_eq!(harness.tree.cursor(), CursorIcon::Default);

    harness.show(page(40.0, RAISE));
    harness.grips("it", part(60.0));
    harness.acted();
    harness.show(off(80.0));
    assert_stands(&mut harness, 80.0);
    harness.drags("it", part(20.0));
    harness.drops("it", part(20.0));
    assert_eq!(harness.acted(), []);
    assert_stands(&mut harness, 80.0);
}

#[test]
fn one_that_is_turned_off_is_out_of_the_hand_also_without_the_keyboard() {
    let root = |slider: Thing| {
        let next = Thing::slider("next", "Other", 20.0, RAISE);
        Thing::column("root").holding([slider, next])
    };
    let slider = |value| Thing::slider("it", "Raise", value, RAISE);
    let mut harness = PageHarness::new(root(slider(20.0)));
    harness.grips("it", part(60.0));
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("next"));
    harness.show(root(changed(slider(80.0), |slider| slider.enabled = false)));
    assert_stands(&mut harness, 80.0);
}

#[test]
fn a_drag_outlasts_pages_another_place_and_what_comes_beside_it() {
    let slider = || Thing::slider("it", "Raise", 20.0, RAISE).wide(400.0);
    let root = |things: Vec<Thing>| Thing::column("root").holding(things);
    let mut harness = PageHarness::new(root(vec![slider()]));
    harness.grips("it", 0.0);
    harness.show(root(vec![Thing::row("new").sized(40.0, 40.0), slider()]));
    harness.drags("it", part(60.0));
    assert_eq!(harness.acted(), [moved("it", 60.0)]);
    // In another parent it is held still: what the page says waits.
    let other = Thing::slider("it", "Raise", 40.0, RAISE).wide(400.0);
    harness.show(root(vec![Thing::row("in it").holding([other])]));
    assert_stands(&mut harness, 60.0);
    harness.drags("it", part(80.0));
    assert_eq!(harness.acted(), [moved("it", 80.0)]);
    harness.drops("it", part(80.0));
    assert_stands(&mut harness, 40.0);
    // One that went takes its drag with it, and the next one is nobody's.
    harness.grips("it", part(80.0));
    harness.show(root(vec![Thing::row("empty")]));
    harness.show(root(vec![slider()]));
    harness.acted();
    harness.show(page(60.0, RAISE));
    assert_stands(&mut harness, 60.0);
    assert_eq!(harness.acted(), []);
}

#[test]
fn the_keyboard_stays_on_it_after_a_drag_and_goes_on_when_it_goes() {
    let root = |things: Vec<Thing>| Thing::column("root").gap(20.0).holding(things);
    let button = || Thing::button("next", parties_plugin_api::page::Weight::Normal, "Next");
    let slider = || Thing::slider("it", "Raise", 20.0, RAISE);
    for gone in [vec![button()], {
        let off = changed(slider(), |slider| slider.enabled = false);
        vec![off, button()]
    }] {
        let mut harness = PageHarness::new(root(vec![slider(), button()]));
        harness.grips("it", 0.0);
        harness.drops("it", part(60.0));
        assert_eq!(harness.focused().as_deref(), Some("it"));
        harness.show(root(gone));
        assert_eq!(harness.focused().as_deref(), Some("next"));
    }
}

#[test]
fn a_slider_the_keyboard_left_in_the_middle_of_a_drag_is_held_until_the_end() {
    let root = |value: f32| {
        let button = Thing::button("next", parties_plugin_api::page::Weight::Normal, "Next");
        Thing::column("root").holding([Thing::slider("it", "Raise", value, RAISE), button])
    };
    let mut harness = PageHarness::new(root(20.0));
    harness.grips("it", 0.0);
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("next"));
    harness.drags("it", part(60.0));
    harness.show(root(100.0));
    assert_stands(&mut harness, 60.0);
    harness.drops("it", part(60.0));
    assert_stands(&mut harness, 100.0);
    assert_eq!(harness.focused().as_deref(), Some("next"));
}

#[test]
fn the_last_place_always_comes_back_and_no_more_than_there_are() {
    let mut harness = PageHarness::new(page(0.0, [0.0, 1.0, 0.0]));
    harness.grips("it", 0.0);
    for step in 1..=1_000 {
        let (x, y) = harness.at_part("it", step as f32 / 1_000.0);
        harness.tree.mouse_move(x, y);
        harness.tree.mouse_move(x, y);
    }
    harness.drops("it", 0.7345);
    let acts = harness.acted();
    assert!(acts.len() <= 1_001, "{}", acts.len());
    let Some(Action::Moved(_, last)) = acts.last() else {
        panic!("nothing was moved");
    };
    assert!((last - harness.stands("it")).abs() < 1e-5);
    assert!((last - 0.7345).abs() < 0.001, "{last}");
}

#[test]
fn it_is_the_slider_of_the_client_and_large_enough_for_a_finger() {
    let tokens = Tokens::for_light(LightId::default());
    let colours = |harness: &mut PageHarness| {
        let quads = harness.quads();
        let rects = quads.iter().filter_map(|quad| match &quad.content {
            lurq::layout::quad::QuadContent::Rect { color, .. } if color.a() > 0 => {
                Some((*color, quad.height))
            }
            _ => None,
        });
        rects.collect::<Vec<_>>()
    };
    let mut harness = PageHarness::new(page(60.0, RAISE));
    let parts = [
        (tokens.switch_track, 3.0),
        (tokens.accent, 3.0),
        (tokens.slider_thumb, 16.0),
    ];
    assert_eq!(colours(&mut harness), parts);
    assert_eq!(harness.bounds("it"), [0.0, 0.0, 800.0, 16.0]);
    harness.show(off(60.0));
    let pale = parts.map(|(color, high)| {
        let alpha = (f32::from(color.a()) * 0.4).round() as u8;
        (color.with_alpha(alpha), high)
    });
    assert_eq!(colours(&mut harness), pale);
    let touch = Begins {
        touch: true,
        ..Begins::default()
    };
    let small = Thing::slider("it", "Raise", 20.0, RAISE).sized(5.0, 5.0);
    let mut harness = PageHarness::with(Thing::column("root").holding([small]), touch);
    assert_eq!(harness.bounds("it")[2..], [48.0, 44.0]);
    // A finger finds it at its upper edge as well.
    let (x, y) = harness.at_part("it", 1.0);
    harness.tree.mouse_move(x, y - 20.0);
    harness
        .tree
        .mouse_down(x, y - 20.0, lurq::app::events::MouseButton::Left);
    harness.let_go((x, y - 20.0));
    assert_eq!(harness.acted(), [moved("it", 100.0)]);
}

#[test]
#[cfg(feature = "mcp")]
fn a_slider_is_called_by_its_name_or_its_label() {
    let called = |harness: &mut PageHarness| {
        let slider = harness.tree.get_element_by_id_mut("in page:it-slider")?;
        slider.description("a11y_name")
    };
    let mut harness = PageHarness::new(page(20.0, RAISE));
    assert_eq!(called(&mut harness).as_deref(), Some("Raise"));
    let named = Thing::slider("it", "Raise", 20.0, RAISE).named("Raise to");
    harness.show(Thing::column("root").holding([named]));
    assert_eq!(called(&mut harness).as_deref(), Some("Raise to"));
}
