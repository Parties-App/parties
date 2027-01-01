//! The colours of a page: what a page changes is there at once, what a person does
//! blends, and what is off is pale and can still be read.

mod common;

use common::{
    colours::{Rgb, contrast, over, rgba},
    page::PageHarness,
};
use lurq::{
    layout::quad::{Quad, QuadContent},
    node::color::Color as Drawn,
};
use parties_plugin_api::page::{Color, Element, TextRole, ThemeColor, Weight};
use parties_ui::{
    fixtures::plugin_pages::{Thing, plain},
    theme::{LightId, Tokens},
};

type Change = fn(Thing) -> Thing;

fn off(thing: Thing) -> Thing {
    thing.changed(|element| match element {
        Element::Button(button) => button.enabled = false,
        Element::Slider(slider) => slider.enabled = false,
        Element::Toggle(toggle) => toggle.enabled = false,
        _ => {}
    })
}

fn button(weight: Weight) -> Thing {
    Thing::button("it", weight, "Call")
}

/// Every colour of the window, in the order it is drawn in.
fn colours(harness: &mut PageHarness) -> Vec<Drawn> {
    let quads = harness.quads();
    quads.iter().filter_map(colour).collect()
}

fn colour(quad: &Quad) -> Option<Drawn> {
    match &quad.content {
        QuadContent::Rect { color, .. } => Some(*color),
        QuadContent::Text { style, .. } => Some(style.color),
        _ => None,
    }
}

/// The colour of the words that say this.
fn ink(harness: &mut PageHarness, words: &str) -> Option<Drawn> {
    let quads = harness.quads();
    quads.iter().find_map(|quad| match &quad.content {
        QuadContent::Text { text, style, .. } if text == words => Some(style.color),
        _ => None,
    })
}

#[test]
fn what_a_page_changes_is_there_at_once() {
    let page = |change: Change| {
        let link = Thing::link("link", TextRole::Body, "a link", "https://example.org/");
        let things = [
            Thing::line("words", TextRole::Body, "words"),
            Thing::line("more", TextRole::Caption, "more"),
            Thing::words("open", TextRole::Body, 0, plain("as many lines")),
            Thing::words("two", TextRole::Body, 2, plain("two lines")),
            Thing::clock("clock", TextRole::Number, 0, true),
            Thing::icon("icon", "clock"),
            Thing::avatar("face", 1, 40.0),
            Thing::button("normal", Weight::Normal, "normal"),
            Thing::button("quiet", Weight::Quiet, "quiet"),
            Thing::button("danger", Weight::Danger, "danger"),
            Thing::button("primary", Weight::Primary, "primary"),
            link,
            Thing::field("field", "a label", ""),
            Thing::field("written", "another", "written"),
            Thing::slider("slider", "a slider", 3.0, [0.0, 10.0, 1.0]),
            Thing::toggle("toggle", "a switch", true),
            Thing::row("row").sized(40.0, 10.0),
        ];
        Thing::column("root").holding(things.map(change))
    };
    let changes: [(&str, Change); 6] = [
        ("what is put in", |thing| {
            thing.changed(|element| match element {
                Element::TextField(field) => field.value.push_str(" more"),
                Element::Slider(slider) => slider.value = 8.0,
                Element::Toggle(toggle) => toggle.on = false,
                _ => {}
            })
        }),
        ("opacity", |thing| thing.styled(|style| style.opacity = 0.5)),
        ("off", off),
        ("fill", |thing| thing.filled(ThemeColor::Good)),
        ("line", |thing| {
            thing.styled(|style| style.border = Some(Color::Theme(ThemeColor::Danger)))
        }),
        ("ink", |thing| {
            thing.styled(|style| style.ink = Some(Color::Theme(ThemeColor::Warning)))
        }),
    ];
    let mut harness = PageHarness::new(page(|thing| thing));
    for (what, change) in changes {
        for change in [change, |thing| thing] {
            let before = colours(&mut harness);
            // The frame the clock of the page asked for is over.
            harness.advance_window(20);
            harness.show(page(change));
            assert_eq!(harness.tree.next_timeline_change(), None, "{what}");
            let after = colours(&mut harness);
            assert_ne!(before, after, "{what}");
            let mut fresh = PageHarness::new(page(change));
            assert_eq!(after, colours(&mut fresh), "{what}");
        }
    }
}

#[test]
fn what_the_pointer_does_blends_and_what_the_page_does_meanwhile_does_not() {
    let page = |fill: Option<ThemeColor>| {
        let it = button(Weight::Normal);
        let it = fill.into_iter().fold(it, Thing::filled);
        Thing::column("root").holding([it, Thing::icon("away", "clock")])
    };
    let tokens = Tokens::for_light(LightId::default());
    let (rests, hovers) = (tokens.control.fill, tokens.control_hover.fill);
    let mut harness = PageHarness::new(page(None));
    assert_eq!(harness.fill("it"), Some(rests));
    harness.move_to("it");
    assert_eq!(harness.fill("it"), Some(rests));
    harness.advance(70);
    let between = harness.fill("it").expect("a fill");
    assert!(
        rests.a() < between.a() && between.a() < hovers.a(),
        "{between:?}"
    );
    harness.advance(100);
    assert_eq!(harness.fill("it"), Some(hovers));
    // The page gives it another one while the pointer is on it, and then none.
    harness.show(page(Some(ThemeColor::Good)));
    assert_eq!(harness.tree.next_timeline_change(), None);
    harness.move_to("away");
    harness.advance(70);
    let between = harness.fill("it").expect("a fill");
    assert!(between != hovers && between != tokens.online, "{between:?}");
    harness.advance(100);
    assert_eq!(harness.fill("it"), Some(tokens.online));
    harness.show(page(None));
    assert_eq!(harness.fill("it"), Some(rests));
}

/// How well the words of a button that is off are seen on it, on the ground of
/// a panel in the light of `tokens`.
fn reads(light: LightId, weight: Weight, opacity: f32) -> f32 {
    let page = off(button(weight)).styled(|style| style.opacity = opacity);
    let mut harness = PageHarness::new(Thing::column("root").holding([page]));
    harness.light.set(light);
    harness.pass();
    let words = ink(&mut harness, "Call").expect("words");
    let opaque: Rgb = std::array::from_fn(|at| rgba(Tokens::for_light(light).ground())[at]);
    // A quiet one has none.
    let fill = harness.fill("it");
    let on = fill.map_or(opaque, |fill| over(rgba(fill), opaque));
    contrast(over(rgba(words), on), on)
}

#[test]
fn what_is_off_is_pale_and_can_be_read() {
    for light in LightId::ALL {
        let tokens = Tokens::for_light(light);
        // Beside the primary one, what they had when this was written, in the
        // light each is seen worst in.
        for (weight, least) in [
            (Weight::Primary, 3.0),
            (Weight::Normal, 3.54),
            (Weight::Danger, 2.36),
            (Weight::Quiet, 2.84),
        ] {
            let seen = reads(light, weight, 1.0);
            assert!(seen >= least, "{light:?} {weight:?}: {seen:.2}");
        }
        let page = |thing| Thing::column("root").holding([thing]);
        let mut harness = PageHarness::new(page(off(button(Weight::Primary))));
        harness.light.set(light);
        harness.pass();
        let pale = |color: Drawn, seen: f32| (f32::from(color.a()) * seen).round() as u8;
        let fill = harness.fill("it").expect("a fill");
        assert_eq!(fill, tokens.accent.with_alpha(pale(tokens.accent, 0.4)));
        let words = ink(&mut harness, "Call").expect("words");
        assert_eq!(words, tokens.text.with_alpha(pale(tokens.text, 0.7)));
        let words = |harness: &mut PageHarness, thing| {
            harness.show(page(thing));
            ink(harness, "Call").expect("words")
        };
        let normal = words(&mut harness, off(button(Weight::Normal)));
        assert_eq!(normal, tokens.text.with_alpha(pale(tokens.text, 0.4)));
        // Its own opacity comes on top.
        let faded = off(button(Weight::Primary)).styled(|style| style.opacity = 0.5);
        let faded = words(&mut harness, faded);
        assert_eq!(faded, tokens.text.with_alpha(pale(tokens.text, 0.35)));
    }
}

#[test]
fn the_words_of_a_hint_are_never_dimmed() {
    let sign = || Thing::sign("it", "close", "Remove");
    let hint = |thing: Thing| {
        let mut harness = PageHarness::new(
            Thing::column("root")
                .gap(40.0)
                .holding([Thing::row("room").sized(200.0, 40.0), thing]),
        );
        harness.move_to("it");
        harness.advance(1_000);
        ink(&mut harness, "Remove")
    };
    let full = Some(Tokens::for_light(LightId::default()).text);
    let faded = |opacity| sign().styled(|style| style.opacity = opacity);
    assert_eq!(hint(sign()), full);
    assert_eq!(hint(faded(0.3)), full);
    assert_eq!(hint(off(sign())), full);
    // Nobody sees what this would be the hint of.
    assert_eq!(hint(faded(0.0)), None);
}

#[test]
fn what_is_put_in_can_be_read_in_every_light() {
    let page = || {
        Thing::column("root").gap(8.0).holding([
            Thing::field("empty", "Search", ""),
            Thing::field("full", "Search", "slow"),
            Thing::toggle("on", "Repeat", true),
            off(Thing::toggle("off", "Only mine", true)),
        ])
    };
    for light in LightId::ALL {
        let tokens = Tokens::for_light(light);
        let ground: Rgb = std::array::from_fn(|at| rgba(tokens.ground())[at]);
        let mut harness = PageHarness::new(page());
        harness.light.set(light);
        harness.pass();
        // The label of an empty field is a word like any other of the page. What is
        // off is as pale as a button that is.
        for (words, least) in [
            ("Search", 4.5),
            ("slow", 4.5),
            ("Repeat", 4.5),
            ("Only mine", 2.84),
        ] {
            let ink = ink(&mut harness, words).expect("words");
            let seen = contrast(over(rgba(ink), ground), ground);
            assert!(seen >= least, "{light:?} {words}: {seen:.2}");
        }
    }
}
