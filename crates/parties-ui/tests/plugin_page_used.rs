//! What a person does on a page: with the pointer, with a finger, and with
//! the keyboard.

mod common;

use std::sync::atomic::Ordering;

use common::page::{Begins, PageHarness, pressed};
use lurq::node::CursorIcon;
use parties_plugin_api::page::{Element, TextRole, Weight};
use parties_ui::{
    fixtures::plugin_pages::Thing,
    theme::{LightId, Tokens},
};

fn button(key: &str) -> Thing {
    Thing::button(key, Weight::Normal, key)
}

fn off(key: &str) -> Thing {
    button(key).changed(|element| {
        if let Element::Button(button) = element {
            button.enabled = false;
        }
    })
}

fn link(key: &str) -> Thing {
    Thing::link(
        key,
        TextRole::Body,
        "SoundCloud",
        "https://example.org/track",
    )
}

fn controls() -> Thing {
    Thing::column("root").gap(20.0).holding([
        button("one"),
        off("two"),
        link("three"),
        Thing::line("words", TextRole::Body, "only words"),
        Thing::sign("four", "close", "Remove"),
    ])
}

#[test]
fn a_press_comes_back_with_the_key_and_a_link_is_only_a_wish() {
    let mut harness = PageHarness::new(controls());
    harness.click("one");
    assert_eq!(harness.acted(), [pressed("one")]);
    // Nothing is opened here: whoever shows the page asks first.
    harness.click("three");
    assert_eq!(harness.acted(), [pressed("three")]);
    harness.click("two");
    harness.click("words");
    assert_eq!(harness.acted(), []);
}

#[test]
fn what_is_pressed_on_a_page_is_not_pressed_behind_it() {
    let page = Thing::row("root").holding([button("one"), link("two")]);
    let mut harness = PageHarness::new(page);
    harness.click("one");
    harness.click("two");
    assert_eq!(harness.acted().len(), 2);
    assert_eq!(harness.behind.load(Ordering::Relaxed), 0);
}

#[test]
fn a_press_that_ends_elsewhere_is_none() {
    let mut harness = PageHarness::new(controls());
    harness.press("one");
    let at = harness.middle("four");
    harness.tree.mouse_move(at.0, at.1);
    harness.let_go(at);
    assert_eq!(harness.acted(), []);
}

#[test]
fn tab_goes_in_the_order_of_the_nodes_and_enter_and_space_press() {
    let mut harness = PageHarness::new(controls());
    let mut stops = Vec::new();
    for _ in 0..3 {
        harness.key("Tab");
        stops.push(harness.focused().expect("a stop"));
        harness.key("Enter");
        harness.key(" ");
    }
    assert_eq!(stops, ["one", "three", "four"]);
    let twice = ["one", "one", "three", "three", "four", "four"];
    assert_eq!(harness.acted(), twice.map(pressed));
}

#[test]
fn the_ring_of_the_client_says_where_the_keyboard_is() {
    let ring = Tokens::for_light(LightId::default()).focus_ring;
    let is_ringed = |harness: &mut PageHarness, key| {
        let [x, y, width, height] = harness.bounds(key);
        harness.advance(500);
        harness.quads().iter().any(|quad| {
            let border = quad.border.and_then(|border| border.top);
            let is_ring = border.is_some_and(|border| border.color == ring && border.width > 1.0);
            // In it or around it, by a few pixels.
            let is_there = (quad.x - x).abs() <= 6.0 && (quad.y - y).abs() <= 6.0;
            let is_so_large =
                (quad.width - width).abs() <= 12.0 && (quad.height - height).abs() <= 12.0;
            is_ring && is_there && is_so_large
        })
    };
    let mut harness = PageHarness::new(controls());
    for key in ["one", "three", "four"] {
        assert!(!is_ringed(&mut harness, key), "{key} before");
        harness.key("Tab");
        assert!(is_ringed(&mut harness, key), "{key}");
    }
}

#[test]
fn the_hand_is_only_over_what_can_be_used() {
    let mut harness = PageHarness::new(controls());
    for (key, cursor) in [
        ("one", CursorIcon::Pointer),
        ("two", CursorIcon::Default),
        ("three", CursorIcon::Pointer),
        ("words", CursorIcon::Default),
        ("four", CursorIcon::Pointer),
    ] {
        harness.move_to(key);
        assert_eq!(harness.tree.cursor(), cursor, "{key}");
    }
}

#[test]
fn the_words_of_a_link_are_underlined_while_the_pointer_is_on_it() {
    let line = |harness: &mut PageHarness| {
        harness.quads().iter().any(|quad| match &quad.content {
            lurq::layout::quad::QuadContent::Text { text, style, .. } if text == "SoundCloud" => {
                let line = style.underline.as_ref();
                line.and_then(|line| line.color)
                    .is_some_and(|color| color.a() > 0)
            }
            _ => false,
        })
    };
    let mut harness = PageHarness::new(controls());
    assert!(!line(&mut harness));
    harness.move_to("three");
    assert!(line(&mut harness));
    harness.move_to("words");
    assert!(!line(&mut harness));
    harness.key("Tab");
    harness.key("Tab");
    assert!(line(&mut harness));
}

#[test]
fn what_is_pressed_is_never_smaller_than_the_client_has_it() {
    let tiny = |thing: Thing| thing.sized(4.0, 4.0);
    let page = || {
        Thing::column("root").holding([
            tiny(button("button")),
            tiny(Thing::sign("sign", "close", "Remove")),
            link("link").high(4.0),
        ])
    };
    let mut pointer = PageHarness::new(page());
    let begins = Begins {
        touch: true,
        ..Begins::default()
    };
    let mut finger = PageHarness::with(page(), begins);
    for (harness, least) in [(&mut pointer, 28.0), (&mut finger, 44.0)] {
        for key in ["button", "sign"] {
            let [_, _, width, height] = harness.bounds(key);
            assert!(
                width >= least && height >= least,
                "{key} {width} x {height}"
            );
        }
        assert!(harness.bounds("link")[3] >= least);
        harness.click("sign");
        assert_eq!(harness.acted(), [pressed("sign")]);
    }
}

#[test]
fn keys_that_are_not_for_the_page_are_heard_by_the_window() {
    let mut harness = PageHarness::new(controls());
    harness.key("Tab");
    harness.keys_behind.lock().expect("no panic").clear();
    let keys = ["Escape", "m", "ArrowDown", "F5"];
    for key in keys {
        harness
            .tree
            .key_down(key.to_owned(), key.to_owned(), false, false, false);
        harness
            .tree
            .key_up(key.to_owned(), key.to_owned(), false, false, false);
        harness.pass();
        assert_eq!(harness.acted(), [], "{key}");
        assert_eq!(harness.focused().as_deref(), Some("one"), "{key}");
    }
    assert_eq!(*harness.keys_behind.lock().expect("no panic"), keys);
}

/// What is said of each to whoever does not see it.
#[cfg(feature = "mcp")]
#[test]
fn what_is_used_has_a_name() {
    let nameless = controls().holding([
        // An empty name says nothing, which is no name for something used.
        button("fifth").named(""),
        button("sixth").named("Another name"),
        Thing::sign("seventh", "close", "Remove").named("Remove the last one"),
        Thing::icon("sign", "clock").named("Time"),
    ]);
    let mut harness = PageHarness::new(nameless);
    let mut said = |key| harness.said(key, "a11y_name");
    assert_eq!(said("one").as_deref(), Some("one"));
    assert_eq!(said("four").as_deref(), Some("Remove"));
    assert_eq!(said("three").as_deref(), Some("SoundCloud"));
    assert_eq!(said("fifth").as_deref(), Some("fifth"));
    assert_eq!(said("sixth").as_deref(), Some("Another name"));
    assert_eq!(said("seventh").as_deref(), Some("Remove the last one"));
    assert_eq!(said("sign").as_deref(), Some("Time"));
}
