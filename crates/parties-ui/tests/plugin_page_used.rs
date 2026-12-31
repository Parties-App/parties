//! What a person does on a page: with the pointer, with a finger, and with
//! the keyboard.

mod common;

use std::sync::atomic::Ordering;

use common::page::{Begins, PageHarness, pressed};
use lurq::{
    layout::{
        quad::{Quad, QuadContent},
        text_style::FontWeight,
    },
    node::CursorIcon,
};
use parties_plugin_api::page::{Align, Element, Justify, TextRole, Weight};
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

/// The weight of the words of a button.
fn weight(harness: &mut PageHarness, label: &str) -> FontWeight {
    let quads = harness.quads();
    let weight = quads.iter().find_map(|quad| match &quad.content {
        QuadContent::Text { text, style, .. } if text == label => Some(style.weight),
        _ => None,
    });
    weight.unwrap_or_else(|| panic!("no {label}"))
}

#[test]
fn only_what_is_first_of_all_has_strong_words_and_for_a_finger_all_have() {
    let weights = [
        ("primary", Weight::Primary),
        ("normal", Weight::Normal),
        ("quiet", Weight::Quiet),
        ("danger", Weight::Danger),
    ];
    let page = || {
        let buttons = weights.map(|(key, weight)| Thing::button(key, weight, key));
        Thing::column("root").holding(buttons)
    };
    let mut pointer = PageHarness::new(page());
    let begins = Begins {
        touch: true,
        ..Begins::default()
    };
    let mut finger = PageHarness::with(page(), begins);
    let of_pointer = weights.map(|(key, _)| weight(&mut pointer, key));
    assert_eq!(of_pointer, [600, 500, 500, 500].map(FontWeight::Numeric));
    let of_finger = weights.map(|(key, _)| weight(&mut finger, key));
    assert_eq!(of_finger, [FontWeight::Numeric(600); 4]);
}

#[test]
fn a_link_is_cut_last_and_its_symbol_never() {
    let row = |width| {
        let artist = Thing::line(
            "artist",
            TextRole::Body,
            "Tomas Verhoeven and the Late Trains",
        );
        Thing::column("root").holding([Thing::row("row")
            .wide(width)
            .gap(8.0)
            .holding([artist, link("it")])])
    };
    let mut harness = PageHarness::new(row(600.0));
    let whole = harness.bounds("it")[2];
    assert!(whole > 60.0);
    for width in [250.0, whole + 28.0, whole + 9.0] {
        harness.show(row(width));
        let [_, _, artist, _] = harness.bounds("artist");
        assert!((harness.bounds("it")[2] - whole).abs() < 0.01, "{width}");
        assert!((artist - (width - 8.0 - whole)).abs() < 0.01, "{artist}");
    }
    // Then its words are.
    harness.show(row(60.0));
    let [x, _, width, _] = harness.bounds("it");
    assert_eq!(harness.bounds("artist")[2], 0.0);
    assert!((x + width - 60.0).abs() < 0.01);
    let quads = harness.quads();
    let symbol = quads
        .iter()
        .find(|quad| matches!(quad.content, QuadContent::Svg { .. }));
    let symbol = symbol.expect("the arrow");
    assert_eq!(symbol.width, 14.0);
    assert!((symbol.x + symbol.width - 60.0).abs() < 0.01);
}

/// The text and the frame of the hint, if there is one.
fn hint(harness: &mut PageHarness) -> Option<(String, [f32; 4])> {
    let quads = harness.quads();
    let fill = Tokens::for_light(LightId::default()).menu.opaque().fill_top;
    let is_frame =
        |quad: &&Quad| matches!(quad.content, QuadContent::Rect { color, .. } if color == fill);
    let frame = quads.iter().find(is_frame)?;
    let text = quads.iter().rev().find_map(|quad| match &quad.content {
        QuadContent::Text { text, .. } => Some(text.clone()),
        _ => None,
    });
    let place = [frame.x, frame.y, frame.width, frame.height];
    Some((text.expect("it has words"), place))
}

#[test]
fn a_symbol_says_what_it_does_once_the_pointer_rests_there() {
    let mut harness = PageHarness::new(controls());
    harness.move_to("four");
    harness.advance(400);
    assert_eq!(hint(&mut harness), None);
    harness.advance(200);
    assert_eq!(hint(&mut harness).expect("a hint").0, "Remove");
    harness.move_to("one");
    assert_eq!(hint(&mut harness), None);
    // One who only passes it does not wait for less the next time.
    harness.move_to("four");
    harness.advance(400);
    harness.move_to("one");
    harness.move_to("four");
    harness.advance(400);
    assert_eq!(hint(&mut harness), None);
    harness.advance(200);
    assert!(hint(&mut harness).is_some());
    // It goes with a press, and the press counts.
    harness.click("four");
    assert_eq!(hint(&mut harness), None);
    assert_eq!(harness.acted(), [pressed("four")]);
    // The keyboard does not wait.
    let mut harness = PageHarness::new(controls());
    for _ in 0..3 {
        harness.key("Tab");
    }
    assert_eq!(hint(&mut harness).expect("a hint").0, "Remove");
}

#[test]
fn a_hint_is_one_short_line_inside_of_the_page() {
    // What people see as one: a letter with its accent, a family of three.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let long = "Parties asks for your recovery phrase ".repeat(20);
    let labels = [
        (long.clone(), format!("{}\u{2026}", &long[..59])),
        (family.repeat(61), format!("{}\u{2026}", family.repeat(59))),
        ("e\u{301}".repeat(60), "e\u{301}".repeat(60)),
        (
            "Remove\nand say why".to_owned(),
            "Remove and say why".to_owned(),
        ),
    ];
    let corners = [
        (Justify::Start, Align::Start),
        (Justify::Start, Align::End),
        (Justify::End, Align::Start),
        (Justify::End, Align::End),
    ];
    let places = corners.map(|corner| [(1_200.0, corner), (340.0, corner)]);
    for (label, said) in &labels {
        for (wide, (justify, align)) in places.into_iter().flatten() {
            let page = Thing::column("root").filling().reaching();
            let page = page.styled(|style| {
                style.justify = justify;
                style.align = align;
            });
            let begins = Begins {
                size: (1_400, 600),
                place: Some([100.0, 200.0, wide, 200.0]),
                ..Begins::default()
            };
            let page = page.holding([Thing::sign("it", "close", label)]);
            let mut harness = PageHarness::with(page, begins);
            harness.move_to("it");
            harness.advance(600);
            let (text, [x, y, width, height]) = hint(&mut harness).expect("a hint");
            if wide == 1_200.0 {
                assert_eq!(&text, said);
            } else {
                // A page with less room says less of it.
                let start = text.trim_end_matches('\u{2026}').trim_end();
                assert!(said.starts_with(start) && start.len() >= 6, "{text}");
            }
            assert_eq!(height, 26.0);
            // The window around the page has room for it, and does not get it.
            assert!(x >= 100.0 && y >= 200.0, "{x} {y}");
            assert!(x + width <= 100.0 + wide, "{x} {width}");
            assert!(y + height <= 400.0, "{y}");
            // Beside its button and not over it.
            let [_, top, _, high] = harness.bounds("it");
            assert!(y + height <= top || y >= top + high, "{y} at {top}");
        }
    }
}

#[test]
fn a_page_with_no_room_for_a_hint_has_none() {
    let begins = Begins {
        size: (340, 36),
        ..Begins::default()
    };
    let page = Thing::column("root").holding([Thing::sign("it", "close", "Remove")]);
    let mut harness = PageHarness::with(page, begins);
    harness.move_to("it");
    harness.advance(600);
    assert_eq!(hint(&mut harness), None);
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

/// An empty name says that nothing is read.
#[cfg(feature = "mcp")]
#[test]
fn a_bar_is_called_by_its_label_unless_the_page_says_no() {
    use parties_plugin_api::page::{Progress, ProgressValue, Shape};
    use parties_ui::fixtures::plugin_pages::plain;

    let bar = |key: &str| {
        let progress = Progress {
            label: plain("How far it is"),
            shape: Shape::Bar,
            value: ProgressValue::Fixed(0.5),
        };
        Thing::progress(key, progress)
    };
    let bars = [
        bar("label"),
        bar("name").named("The song"),
        bar("nothing").named(""),
    ];
    let mut harness = PageHarness::new(Thing::column("root").holding(bars));
    let mut said = |key| harness.said(key, "a11y_name");
    assert_eq!(said("label").as_deref(), Some("How far it is"));
    assert_eq!(said("name").as_deref(), Some("The song"));
    assert_eq!(said("nothing"), None);
}
