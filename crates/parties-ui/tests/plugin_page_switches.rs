//! The switches of a page, and what holds for all that a person puts something in
//! with: which shortcuts go on working, and what a full page of them is.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::toggled,
};
use lurq::{
    layout::quad::QuadContent,
    node::{CursorIcon, color::Color},
};
use parties_plugin_api::page::{Element, ThemeColor};
use parties_ui::{
    fixtures::plugin_pages::{
        Thing,
        many::{Kind, MOST, Other, many},
    },
    theme::{LightId, Tokens},
};

fn page(on: bool) -> Thing {
    Thing::column("root").holding([Thing::toggle("it", "Sound", on)])
}

fn off(on: bool) -> Thing {
    let switch = Thing::toggle("it", "Sound", on).changed(|element| {
        if let Element::Toggle(toggle) = element {
            toggle.enabled = false;
        }
    });
    Thing::column("root").holding([switch])
}

/// Whether the track has the colour of one that is on.
fn is_on(harness: &mut PageHarness) -> bool {
    // What the person does blends.
    harness.advance(1_000);
    let tokens = Tokens::for_light(LightId::default());
    let quads = harness.quads();
    let track = quads
        .iter()
        .find(|quad| (quad.width, quad.height) == (36.0, 20.0));
    let Some(QuadContent::Rect { color, .. }) = track.map(|track| &track.content) else {
        panic!("no switch");
    };
    let (on, off) = (tokens.accent, tokens.switch_track);
    let is = |one: lurq::node::color::Color| {
        [color.r(), color.g(), color.b()] == [one.r(), one.g(), one.b()]
    };
    assert!(is(on) || is(off), "{color:?}");
    is(on)
}

#[test]
fn it_stands_at_once_where_it_was_put_and_then_as_the_page_says() {
    let mut harness = PageHarness::new(page(false));
    assert!(!is_on(&mut harness));
    harness.click("it");
    assert!(is_on(&mut harness));
    harness.key("Tab");
    harness.key(" ");
    harness.key("Enter");
    harness.key("Enter");
    let all = [true, false, true, false].map(|on| toggled("it", on));
    assert_eq!(harness.acted(), all);
    assert!(!is_on(&mut harness));
    harness.click("it");
    // The page answers with it, and then turns it back.
    for on in [true, false, true] {
        harness.show(page(on));
        assert_eq!(is_on(&mut harness), on);
    }
    harness.acted();
    harness.click("it");
    assert_eq!(harness.acted(), [toggled("it", false)]);
    // A page that was taken before the person turned it says nothing of that.
    harness.put(
        Thing::column("root").holding([Thing::toggle("it", "Sound", false), Thing::row("new")]),
    );
    harness.stroke("Enter");
    harness.pass();
    assert_eq!(harness.acted(), [toggled("it", true)]);
    assert!(is_on(&mut harness));
}

#[test]
fn what_is_off_cannot_be_turned() {
    let mut harness = PageHarness::new(off(true));
    harness.click("it");
    harness.key("Tab");
    assert_eq!(harness.focused(), None);
    harness.key("Enter");
    assert_eq!(harness.acted(), []);
    assert!(is_on(&mut harness));
    harness.move_to("it");
    assert_eq!(harness.tree.cursor(), CursorIcon::Default);
    harness.show(page(true));
    harness.move_to("it");
    assert_eq!(harness.tree.cursor(), CursorIcon::Pointer);
}

#[test]
fn it_is_large_enough_and_the_switch_stands_at_the_end() {
    let size = |harness: &mut PageHarness| {
        let [_, _, width, height] = harness.bounds("it");
        [width, height]
    };
    let wide = || Thing::toggle("it", "Sound", true).wide(300.0);
    let mut harness = PageHarness::new(Thing::row("root").holding([wide()]));
    assert_eq!(size(&mut harness), [300.0, 28.0]);
    let quads = harness.quads();
    let track = quads
        .iter()
        .find(|quad| (quad.width, quad.height) == (36.0, 20.0));
    assert_eq!(track.map(|track| track.x), Some(264.0));
    let small = || Thing::toggle("it", "", true).sized(5.0, 5.0);
    let touch = Begins {
        touch: true,
        ..Begins::default()
    };
    let mut harness = PageHarness::with(Thing::row("root").holding([small()]), touch);
    assert_eq!(size(&mut harness), [44.0, 44.0]);
    // By itself it is as wide as its words and the switch.
    harness.show(Thing::row("root").holding([Thing::toggle("it", "Sound", true)]));
    let [width, _] = size(&mut harness);
    assert!((70.0..120.0).contains(&width), "{width}");
}

/// The colours of a page with one of them: its words, its track and its knob.
fn colours(page: Thing) -> Vec<Color> {
    let mut harness = PageHarness::new(page);
    let quads = harness.quads();
    quads
        .iter()
        .filter_map(|quad| match &quad.content {
            QuadContent::Rect { color, .. } if color.a() > 0 => Some(*color),
            QuadContent::Text { style, .. } => Some(style.color),
            _ => None,
        })
        .collect()
}

#[test]
fn its_words_have_the_ink_of_the_page_and_all_of_it_fades() {
    let tokens = Tokens::for_light(LightId::default());
    let pale = |colours: [Color; 3], seen: f32| {
        colours.map(|color| color.with_alpha((f32::from(color.a()) * seen).round() as u8))
    };
    let styled = Thing::toggle("it", "Sound", true)
        .ink(ThemeColor::Good)
        .styled(|style| style.opacity = 0.5);
    let has = [tokens.online, tokens.accent, tokens.on_accent];
    let styled = Thing::column("root").holding([styled]);
    assert_eq!(colours(styled), pale(has, 0.5));
    let has = [tokens.text, tokens.switch_track, tokens.switch_knob];
    assert_eq!(colours(page(false)), has);
    assert_eq!(colours(off(false)), pale(has, 0.4));
}

#[test]
fn the_shortcuts_of_the_window_hear_a_key_that_is_pressed_on_one() {
    let mut harness = PageHarness::new(Thing::column("root").holding([
        Thing::toggle("it", "Sound", true),
        Thing::slider("slider", "How loud", 5.0, [0.0, 10.0, 1.0]),
    ]));
    for key in ["it", "slider"] {
        harness.key("Tab");
        assert_eq!(harness.focused().as_deref(), Some(key));
        harness.keys_behind.lock().expect("no panic").clear();
        harness.key("m");
        let behind = harness.keys_behind.lock().expect("no panic").clone();
        assert_eq!(behind, ["m"], "{key}");
    }
    assert_eq!(harness.acted(), []);
}

#[test]
#[cfg(feature = "mcp")]
fn it_says_what_it_is_what_it_is_called_and_whether_it_is_on() {
    let mut harness = PageHarness::new(page(true));
    let said = |harness: &mut PageHarness, what: &str| harness.said("it", what).unwrap_or_default();
    assert_eq!(said(&mut harness, "a11y_role"), "switch");
    assert_eq!(said(&mut harness, "a11y_name"), "Sound");
    assert_eq!(said(&mut harness, "a11y_checked"), "true");
    harness.click("it");
    assert_eq!(said(&mut harness, "a11y_checked"), "false");
    let named = Thing::toggle("it", "Sound", true).named("Sound of the table");
    harness.show(Thing::column("root").holding([named]));
    assert_eq!(said(&mut harness, "a11y_name"), "Sound of the table");
    harness.show(off(true));
    assert_eq!(said(&mut harness, "a11y_disabled"), "true");
}

/// Each of them is another one with each page, and none of them is drawn by itself:
/// that costs as much as all of them together.
#[test]
fn a_full_page_of_any_of_them_is_drawn_as_one() {
    for kind in [
        Kind::Field,
        Kind::LongField,
        Kind::FullField,
        Kind::Slider,
        Kind::Switch,
    ] {
        for other in [Other::Content, Other::Look, Other::Order] {
            let mut harness = PageHarness::new(Thing::row("before"));
            harness.show_page(many(kind, other, MOST, 0));
            let page = many(kind, other, MOST, 1);
            let drawn = harness.renders(|harness| harness.show_page(page));
            let by_themselves = drawn.iter().filter(|render| render.is_by_itself);
            let count = by_themselves.count();
            assert!(count <= 4, "{kind:?} {other:?}: {count}");
        }
    }
}
