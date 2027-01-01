//! What a page of a plugin is made of, as the window draws it.

mod common;

use std::collections::BTreeSet;

use common::page::{Begins, PageHarness, pressed};
use lurq::layout::quad::QuadContent;
use parties_plugin_api::page::{
    Axis, Button, Element, Length, Progress, ProgressValue, Scroll, Shape, Size, Slider, TextField,
    TextRole, ThemeColor, Toggle, Weight,
};
use parties_ui::{
    components::plugin_page::{SYMBOLS, symbol},
    fixtures::plugin_pages::{Thing, button, music_queue, people, plain, poker_session},
    theme::{LightId, Tokens},
};

fn body(key: &str, text: &str) -> Thing {
    Thing::line(key, TextRole::Body, text)
}

fn right([x, _, width, _]: [f32; 4]) -> f32 {
    x + width
}

fn bottom([_, y, _, height]: [f32; 4]) -> f32 {
    y + height
}

#[test]
fn what_is_in_a_row_a_column_and_a_stack_lies_there() {
    let three = |prefix: &str| {
        ["a", "b", "c"].map(|key| body(&format!("{prefix}{key}"), "text").sized(40.0, 20.0))
    };
    let mut harness = PageHarness::new(Thing::column("root").holding([
        Thing::row("row").gap(10.0).holding(three("r")),
        Thing::column("column").gap(5.0).holding(three("c")),
        Thing::stack("stack").holding(three("s")),
    ]));
    assert_eq!(harness.bounds("ra"), [0.0, 0.0, 40.0, 20.0]);
    assert_eq!(harness.bounds("rc"), [100.0, 0.0, 40.0, 20.0]);
    assert_eq!(harness.bounds("row"), [0.0, 0.0, 140.0, 20.0]);
    assert_eq!(harness.bounds("cc"), [0.0, 70.0, 40.0, 20.0]);
    assert_eq!(harness.bounds("column"), [0.0, 20.0, 40.0, 70.0]);
    assert_eq!(harness.bounds("sa"), harness.bounds("sc"));
    assert_eq!(harness.bounds("stack"), [0.0, 90.0, 40.0, 20.0]);
}

#[test]
fn a_scroll_goes_along_its_axis_and_ends_at_its_frame() {
    let page = |axis| {
        let things = (0..20).map(|at| body(&format!("{at}"), "text").sized(50.0, 50.0));
        let scroll = Thing::new(
            "scroll",
            Element::Scroll(Scroll {
                axis,
                movable: false,
            }),
        );
        Thing::stack("root").holding([scroll.sized(200.0, 200.0).holding(things)])
    };
    let mut harness = PageHarness::new(page(Axis::Horizontal));
    assert_eq!(harness.bounds("scroll"), [0.0, 0.0, 200.0, 200.0]);
    assert_eq!(harness.bounds("5"), [250.0, 0.0, 50.0, 50.0]);
    harness.show(page(Axis::Vertical));
    assert_eq!(harness.bounds("scroll"), [0.0, 0.0, 200.0, 200.0]);
    assert_eq!(harness.bounds("5"), [0.0, 250.0, 50.0, 50.0]);
}

#[test]
fn a_symbol_the_client_does_not_have_leaves_its_place_empty() {
    let mut harness = PageHarness::new(Thing::row("root").holding([
        Thing::icon("known", "clock").named("Time"),
        Thing::icon("unknown", "no-such-symbol"),
        body("after", "text"),
    ]));
    assert_eq!(harness.bounds("known")[2..], [16.0, 16.0]);
    assert_eq!(harness.bounds("unknown")[2..], [0.0, 0.0]);
    assert_eq!(harness.bounds("after")[0], 16.0);
}

#[test]
fn every_symbol_is_found_by_its_name_and_the_document_lists_them_all() {
    // GitHub's Windows checks the file out with CRLF.
    let document = include_str!("../../../docs/architecture/21-plugins.md").replace("\r\n", "\n");
    let listed = document
        .split_once("**The symbols and their names:**")
        .and_then(|(_, after)| after.split_once("\n\n"))
        .expect("section 5.2 lists the symbols")
        .0;
    let listed: Vec<_> = listed.split('`').skip(1).step_by(2).collect();
    let names: Vec<_> = SYMBOLS.iter().map(|(name, _)| *name).collect();
    assert_eq!(listed, names);
    for (name, icon) in SYMBOLS {
        assert_eq!(symbol(name), Some(*icon), "{name}");
    }
    assert_eq!(symbol("no-such-symbol"), None);
}

#[test]
fn who_speaks_has_the_ring_and_a_new_name_is_drawn() {
    let mut harness = PageHarness::new(Thing::row("root").holding([
        Thing::avatar("one", 1, 40.0),
        Thing::avatar("two", 2, 40.0),
        Thing::avatar("nobody", 77, 40.0),
    ]));
    harness.board.set_people(people());
    harness.pass();
    assert_eq!(harness.text("one"), "N");
    assert_eq!(harness.bounds("nobody")[2..], [40.0, 40.0]);
    let accent = Tokens::for_light(LightId::default()).accent;
    let ringed = |harness: &mut PageHarness, key| {
        let [x, y, width, height] = harness.bounds(key);
        let (x, y) = (x + width / 2.0, y + height / 2.0);
        let is_here = |quad: &lurq::layout::quad::Quad| {
            quad.x <= x && x <= quad.x + quad.width && quad.y <= y && y <= quad.y + quad.height
        };
        let quads = harness.quads();
        quads.iter().filter(|quad| is_here(quad)).any(|quad| {
            let border = quad.border.and_then(|border| border.top);
            border.is_some_and(|border| border.color == accent)
        })
    };
    assert!(!ringed(&mut harness, "one"));
    let only_two = BTreeSet::from([2]);
    let drawn = harness.drawn(|harness| {
        harness.board.set_speaking(only_two);
        harness.pass();
    });
    assert_eq!(drawn, 1);
    assert!(ringed(&mut harness, "two") && !ringed(&mut harness, "one"));
    let drawn = harness.drawn(|harness| {
        let mut people = people();
        people[0].avatar = parties_ui::model::Avatar::monogram("Zoe");
        harness.board.set_people(people);
        harness.pass();
    });
    assert_eq!((drawn, harness.text("one")), (1, "Z".to_owned()));
}

#[test]
fn a_button_has_a_label_a_symbol_or_the_symbol_alone() {
    let with = |change: fn(&mut Button)| {
        let mut made = button(Weight::Normal, "Skip");
        change(&mut made);
        made
    };
    let mut harness = PageHarness::new(Thing::column("root").holding([
        Thing::pressed("plain", button(Weight::Normal, "Skip")),
        Thing::pressed(
            "signed",
            with(|button| button.icon = Some("skip".to_owned())),
        ),
        Thing::sign("bare", "skip", "Skip"),
        // Without the symbol there would be nothing to see.
        Thing::sign("unknown", "no-such-symbol", "Skip"),
    ]));
    let [_, _, plain, height] = harness.bounds("plain");
    assert_eq!(height, 34.0);
    let signed = harness.bounds("signed");
    assert_eq!(signed[2], plain + 16.0 + 8.0);
    assert_eq!(harness.bounds("bare")[2..], [34.0, 34.0]);
    assert_eq!(harness.text("bare"), "");
    assert_eq!(harness.text("unknown"), "Skip");
    harness.click("bare");
    assert_eq!(harness.acted(), [pressed("bare")]);
}

#[test]
fn the_weights_of_a_button_look_as_those_of_the_client() {
    let weights = [
        Weight::Primary,
        Weight::Normal,
        Weight::Quiet,
        Weight::Danger,
    ];
    let mut harness = PageHarness::new(
        Thing::row("root")
            .holding(weights.map(|weight| Thing::button(format!("{weight:?}"), weight, "Go"))),
    );
    let tokens = Tokens::for_light(LightId::default());
    assert_eq!(harness.fill("Primary"), Some(tokens.accent));
    assert_eq!(harness.fill("Normal"), Some(tokens.control.fill));
    assert_eq!(harness.fill("Danger"), Some(tokens.control_danger.fill));
    assert_eq!(harness.fill("Quiet").map(|fill| fill.a()), Some(0));
}

#[test]
fn a_divider_goes_across_what_it_is_in() {
    let mut harness = PageHarness::new(Thing::column("root").wide(300.0).holding([
        Thing::new("under", Element::Divider),
        Thing::row("row").high(40.0).holding([
            body("left", "left"),
            Thing::new("between", Element::Divider),
            body("right", "right"),
        ]),
    ]));
    assert_eq!(harness.bounds("under"), [0.0, 0.0, 300.0, 1.0]);
    assert_eq!(harness.bounds("between")[2..], [1.0, 40.0]);
}

/// How much of the bar is full, in pixels.
fn filled(harness: &mut PageHarness, key: &str) -> f32 {
    let [x, y, width, height] = harness.bounds(key);
    let accent = Tokens::for_light(LightId::default()).accent;
    let quads = harness.quads();
    let full = quads.iter().find(|quad| {
        let is_full = matches!(quad.content, QuadContent::Rect { color, .. } if color == accent);
        is_full && quad.x == x && quad.y == y && quad.height == height
    });
    full.map_or(0.0, |quad| quad.width.min(width))
}

#[test]
fn a_bar_is_full_by_its_share() {
    let bar = |share| {
        let progress = Progress {
            label: plain("Loading"),
            shape: Shape::Bar,
            value: ProgressValue::Fixed(share),
        };
        Thing::stack("root")
            .wide(400.0)
            .holding([Thing::progress("bar", progress)])
    };
    let mut harness = PageHarness::new(bar(0.25));
    assert_eq!(harness.bounds("bar"), [0.0, 0.0, 400.0, 3.0]);
    assert_eq!(filled(&mut harness, "bar"), 100.0);
    harness.show(bar(1.0));
    assert_eq!(filled(&mut harness, "bar"), 400.0);
    harness.show(bar(0.0));
    assert_eq!(filled(&mut harness, "bar"), 0.0);
}

#[test]
fn what_is_not_drawn_yet_leaves_its_place() {
    let field = TextField {
        label: plain("Address"),
        value: "typed".to_owned(),
        most: 10,
        icon: None,
        clear: false,
    };
    let slider = Slider {
        label: plain("Raise"),
        value: 1.0,
        least: 0.0,
        most: 2.0,
        step: 1.0,
        enabled: true,
    };
    let toggle = Toggle {
        label: plain("Sound"),
        on: true,
        enabled: true,
    };
    let ring = Progress {
        label: plain("Time"),
        shape: Shape::Ring,
        value: ProgressValue::Fixed(0.5),
    };
    let scene = Size {
        width: 100.0,
        height: 50.0,
    };
    let absent = [
        ("field", Element::TextField(field)),
        ("slider", Element::Slider(slider)),
        ("toggle", Element::Toggle(toggle)),
        ("ring", Element::Progress(ring)),
        ("scene", Element::Scene(scene)),
    ];
    let things = absent.map(|(key, element)| Thing::new(key, element).sized(60.0, 30.0));
    let mut harness = PageHarness::new(Thing::column("root").holding(things));
    for (at, key) in ["field", "slider", "toggle", "ring", "scene"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            harness.bounds(key),
            [0.0, 30.0 * at as f32, 60.0, 30.0],
            "{key}"
        );
    }
    assert_eq!(harness.read(), Vec::<String>::new());
    harness.key("Tab");
    assert_eq!(harness.focused(), None);
}

#[test]
fn a_link_is_its_words_and_the_symbol_that_leads_out() {
    let link = Thing::link(
        "link",
        TextRole::Detail,
        "SoundCloud",
        "https://example.org/",
    );
    let mut harness = PageHarness::new(Thing::row("root").holding([link, body("after", "text")]));
    assert_eq!(harness.text("link"), "SoundCloud");
    let [x, _, width, height] = harness.bounds("link");
    assert_eq!((x, height), (0.0, 28.0));
    assert_eq!(harness.bounds("after")[0], width);
}

#[test]
fn the_pages_of_the_drawings_fit_in_their_place() {
    type Made = (
        std::sync::Arc<parties_plugin_api::page::Page>,
        parties_ui::components::plugin_page::PageBoard,
    );
    let pages: [fn(f32, bool) -> Made; 2] = [music_queue, poker_session];
    for (page, (width, height)) in pages
        .into_iter()
        .flat_map(|page| [(1108, 708), (400, 708), (340, 404)].map(|size| (page, size)))
    {
        let begins = Begins {
            size: (width, height),
            ..Begins::default()
        };
        let mut harness = PageHarness::with(Thing::row("before"), begins);
        let (page, _) = page(width as f32, false);
        harness.show_page(std::sync::Arc::clone(&page));
        let root = page.nodes()[0].key.clone();
        assert_eq!(
            harness.bounds(&root),
            [0.0, 0.0, width as f32, height as f32]
        );
        // What does not scroll ends inside of what it lies in.
        for node in page.nodes() {
            if matches!(node.element, Element::Scroll(_)) {
                continue;
            }
            let outer = harness.bounds(&node.key);
            for child in &node.children {
                let child = &page.nodes()[*child as usize].key;
                let inner = harness.bounds(child);
                assert!(
                    right(inner) <= right(outer) + 0.5 && bottom(inner) <= bottom(outer) + 0.5,
                    "{child} {inner:?} in {} {outer:?} of {width} x {height}",
                    node.key
                );
            }
        }
    }
}

#[test]
fn a_text_gives_way_in_a_row_and_what_has_a_length_does_not() {
    let long = "a title that is much longer than the row it is in has any room for";
    let mut harness = PageHarness::new(Thing::row("root").wide(300.0).gap(10.0).holding([
        body("title", long),
        body("time", "3:48").wide(50.0).ink(ThemeColor::QuietInk),
        Thing::button("cross", Weight::Normal, "Remove"),
    ]));
    assert!((right(harness.bounds("cross")) - 300.0).abs() < 0.01);
    assert_eq!(harness.bounds("time")[2], 50.0);
    assert!(harness.bounds("title")[2] > 50.0);
    // What takes what is left takes that.
    let share = body("title", "short").styled(|style| style.width = Length::Share(1.0));
    harness.show(
        Thing::row("root")
            .wide(300.0)
            .holding([share, body("time", "3:48").wide(50.0)]),
    );
    assert_eq!(
        harness.bounds("title"),
        [0.0, 0.0, 250.0, harness.bounds("title")[3]]
    );
}
