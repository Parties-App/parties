//! The fields of a page: what a person writes comes back, and what the page says
//! of them meanwhile takes nothing of it away.

mod common;

use common::{
    page::{Begins, PageHarness},
    page_controls::{PHRASE, entered, typed},
};
use lurq::{app::events::ImeEvent, layout::quad::QuadContent, node::CursorIcon};
use parties_plugin_api::page::{Element, TextField};
use parties_ui::{
    fixtures::plugin_pages::Thing,
    theme::{LightId, Tokens},
};

/// The page of one field whose value is `value`.
fn says(value: &str) -> Thing {
    Thing::column("root").holding([Thing::field("it", "Search", value)])
}

fn changed(change: impl FnOnce(&mut TextField)) -> Thing {
    let field = Thing::field("it", "Search", "").changed(|element| {
        if let Element::TextField(field) = element {
            change(field);
        }
    });
    Thing::column("root").holding([field])
}

/// One that has the keyboard.
fn in_field(page: Thing) -> PageHarness {
    let mut harness = PageHarness::new(page);
    harness.click("it");
    assert_eq!(harness.focused().as_deref(), Some("it"));
    harness
}

/// The words that are drawn.
fn drawn(harness: &mut PageHarness) -> Vec<String> {
    let quads = harness.quads();
    let words = quads.iter().filter_map(|quad| match &quad.content {
        QuadContent::Text { text, .. } => Some(text.to_string()),
        _ => None,
    });
    words.collect()
}

fn is_drawn(harness: &mut PageHarness, words: &str) -> bool {
    drawn(harness).iter().any(|drawn| drawn == words)
}

/// Whether it says that a recovery phrase went to nobody.
fn warns(harness: &mut PageHarness) -> bool {
    says_of_phrase(harness, "recovery phrase")
}

fn says_of_phrase(harness: &mut PageHarness, words: &str) -> bool {
    drawn(harness).iter().any(|drawn| drawn.contains(words))
}

#[test]
fn each_letter_and_enter_come_back_with_all_that_is_in_the_field() {
    let mut harness = in_field(says(""));
    assert!(is_drawn(&mut harness, "Search"));
    harness.types("ab");
    assert!(!is_drawn(&mut harness, "Search"));
    harness.key("Backspace");
    harness.key("Enter");
    let acts = ["a", "ab", "a"].map(|text| typed("it", text));
    let acts = acts.into_iter().chain([entered("it", "a")]);
    assert_eq!(harness.acted(), acts.collect::<Vec<_>>());
    // Enter leaves the keyboard where it is, and what is written.
    assert_eq!(harness.focused().as_deref(), Some("it"));
    assert_eq!(harness.written("it"), "a");
}

#[test]
fn the_cross_is_there_while_something_is_and_empties_the_field() {
    let page = |value: &str| {
        changed(|field| {
            field.clear = true;
            field.value = value.to_owned();
        })
    };
    let mut harness = in_field(page(""));
    let cross = |harness: &mut PageHarness| {
        let cross = harness.tree.find_element(|one| one.has_class("clear"));
        cross.map(|cross| cross.bounds())
    };
    assert!(cross(&mut harness).is_none());
    harness.types("ab");
    let at = cross(&mut harness).expect("a cross");
    // Tab does not stop at it: it goes on, and as nothing follows, back.
    harness.key("Tab");
    assert_ne!(harness.tree.focused_element().map(|it| it.node_id()), None);
    harness.acted();
    let at = (at.x + at.width / 2.0, at.y + at.height / 2.0);
    harness.tree.mouse_move(at.0, at.1);
    assert_eq!(harness.tree.cursor(), CursorIcon::Pointer);
    harness
        .tree
        .mouse_down(at.0, at.1, lurq::app::events::MouseButton::Left);
    harness.let_go(at);
    assert_eq!(harness.acted(), [typed("it", "")]);
    assert_eq!(harness.written("it"), "");
    assert!(cross(&mut harness).is_none());
    assert_eq!(harness.focused().as_deref(), Some("it"));
}

#[test]
fn a_field_takes_as_much_as_the_page_says_and_one_line_that_can_be_read() {
    let mut harness = in_field(changed(|field| field.most = 4));
    harness.pastes("a\nb\u{202e}cde");
    assert_eq!(harness.written("it"), "a bc");
    harness.types("x");
    assert_eq!(harness.written("it"), "a bc");
    assert_eq!(harness.acted(), [typed("it", "a bc")]);
    // One step back takes all of it away, and it is heard.
    harness.command('z');
    assert_eq!(harness.written("it"), "");
    assert_eq!(harness.acted(), [typed("it", "")]);
    // What is chosen makes room, and the caret stands behind what came.
    harness.types("abcd");
    for _ in 0..3 {
        harness.key("ArrowLeft");
    }
    harness.key("Backspace");
    harness.pastes("12");
    harness.types("3");
    assert_eq!(harness.written("it"), "1bcd");
    harness.command('a');
    harness.pastes("wxyz and more");
    assert_eq!(harness.written("it"), "wxyz");
    // What has room is made readable as well.
    let mut harness = in_field(says(""));
    harness.pastes("b\u{202e}c");
    assert_eq!(harness.written("it"), "bc");
    assert_eq!(harness.acted(), [typed("it", "bc")]);
}

#[test]
fn late_echoes_take_no_letter_away_and_do_not_move_the_caret() {
    let mut harness = in_field(says(""));
    harness.types("abc");
    harness.key("ArrowLeft");
    for late in ["a", "ab", "abc"] {
        harness.show(says(late));
        assert_eq!(harness.written("it"), "abc");
    }
    harness.types("x");
    assert_eq!(harness.written("it"), "abxc");
    // The same again is no word of its own, whatever was written since.
    harness.show(says("abc"));
    harness.types("y");
    harness.show(says("abxc"));
    harness.show(says("abxyc"));
    harness.types("z");
    assert_eq!(harness.written("it"), "abxyzc");
}

#[test]
fn an_echo_that_waits_to_be_drawn_gives_way_to_what_is_written_meanwhile() {
    let mut harness = in_field(says(""));
    harness.types("ab");
    // The page went its own way, and then an echo of before that comes.
    harness.show(says("other"));
    harness.put(says("ab"));
    harness.stroke("x");
    harness.pass();
    assert_eq!(harness.written("it"), "otherx");
}

#[test]
fn what_is_there_already_does_not_move_the_caret_when_the_page_says_it() {
    let mut harness = in_field(says(""));
    harness.types("abc");
    harness.key("ArrowLeft");
    // However long ago it was written.
    harness.advance_window(6_000);
    harness.show(says("abc"));
    harness.types("x");
    assert_eq!(harness.written("it"), "abxc");
}

#[test]
fn several_letters_and_pages_within_one_turn() {
    let mut harness = in_field(says(""));
    for letter in ["a", "b", "c"] {
        harness.stroke(letter);
    }
    harness.put(says("a"));
    harness.stroke("d");
    harness.put(says("ab"));
    harness.pass();
    assert_eq!(harness.written("it"), "abcd");
    let all = ["a", "ab", "abc", "abcd"].map(|text| typed("it", text));
    assert_eq!(harness.acted(), all);
    // Another word of the page and then an echo before the window draws: the last
    // one counts, and that is what is there.
    harness.put(says("other"));
    harness.stroke("e");
    harness.put(says("abcde"));
    harness.pass();
    assert_eq!(harness.written("it"), "abcde");
}

#[test]
fn what_the_page_puts_in_wins_also_over_what_is_written_meanwhile() {
    let mut harness = in_field(says(""));
    harness.types("cat");
    harness.show(says("Cat!"));
    assert_eq!(harness.written("it"), "Cat!");
    // It was taken, and the person writes on before it is drawn.
    harness.put(says("Dog"));
    harness.stroke("x");
    harness.pass();
    assert_eq!(harness.written("it"), "Dog");
    harness.types("s");
    assert_eq!(harness.written("it"), "Dogs");
    // What the client part never heard from the field is never an echo.
    harness.show(says("Dogs and cats"));
    assert_eq!(harness.written("it"), "Dogs and cats");
}

#[test]
fn a_page_empties_the_field_after_enter() {
    // One that echoes what it hears.
    let mut harness = in_field(says(""));
    harness.types("hi");
    harness.show(says("hi"));
    harness.key("Enter");
    harness.show(says(""));
    assert_eq!(harness.written("it"), "");
    // One that says nothing else, ever. Only another page is a page.
    let page = |count: &str| {
        let said = Thing::line("said", parties_plugin_api::page::TextRole::Body, count);
        Thing::column("root").holding([Thing::field("it", "Search", ""), said])
    };
    let mut harness = in_field(page("0"));
    harness.types("hi");
    harness.show(page("1"));
    assert_eq!(harness.written("it"), "hi");
    harness.key("Enter");
    harness.show(page("2"));
    assert_eq!(harness.written("it"), "");
    // Who writes on after Enter keeps that.
    harness.types("one");
    harness.key("Enter");
    harness.types("s");
    harness.show(page("3"));
    assert_eq!(harness.written("it"), "ones");
}

/// An empty field is what the page wants after Enter, and no echo of a letter that
/// was taken back before.
#[test]
fn a_page_empties_the_field_after_enter_also_where_the_person_had_done_so_before() {
    let mut harness = in_field(says(""));
    harness.types("a");
    harness.show(says("a"));
    harness.key("Backspace");
    harness.types("hi");
    harness.key("Enter");
    harness.show(says(""));
    assert_eq!(harness.written("it"), "");
}

#[test]
fn a_page_changes_the_field_while_an_input_method_composes() {
    let compose = |harness: &mut PageHarness, text: &str| {
        harness.tree.ime(ImeEvent::Preedit {
            text: text.to_owned(),
            cursor: Some((text.len(), text.len())),
        });
        harness.pass();
    };
    let commit = |harness: &mut PageHarness, text: &str| {
        compose(harness, "");
        harness.tree.ime(ImeEvent::Commit(text.to_owned()));
        harness.pass();
    };
    let mut harness = in_field(says(""));
    harness.types("a");
    harness.acted();
    compose(&mut harness, "ni");
    // What is composed is not in the field yet, and nobody hears it.
    assert_eq!(harness.acted(), []);
    harness.show(says("a"));
    assert_eq!(harness.composed("it").as_deref(), Some("ni"));
    harness.show(says("page "));
    assert_eq!(harness.composed("it").as_deref(), Some("ni"));
    assert_eq!(harness.written("it"), "page ");
    commit(&mut harness, "\u{4f60}");
    assert_eq!(harness.written("it"), "page \u{4f60}");
    assert_eq!(harness.acted(), [typed("it", "page \u{4f60}")]);
    // What is put in at once is cut as anything else is.
    harness.show(changed(|field| {
        (field.value, field.most) = ("abc".to_owned(), 4);
    }));
    compose(&mut harness, "nihao");
    commit(&mut harness, "\u{4f60}\u{597d}");
    assert_eq!(harness.written("it"), "abc\u{4f60}");
}

#[test]
fn a_recovery_phrase_is_told_to_nobody_and_the_field_says_why() {
    let mut harness = in_field(says(""));
    harness.pastes(PHRASE);
    assert_eq!(harness.written("it"), PHRASE);
    assert!(warns(&mut harness));
    harness.key("Enter");
    // Nor is what is left of it, nor what is beside it, nor a page that is late.
    harness.key("Backspace");
    harness.types("x");
    harness.show(
        Thing::column("root")
            .holding([Thing::field("it", "Search", ""), Thing::row("another page")]),
    );
    harness.key("Enter");
    assert_eq!(harness.acted(), []);
    assert!(warns(&mut harness));
    // Another text in its place is heard, and taking that back is not.
    harness.command('a');
    harness.types("y");
    assert_eq!(harness.acted(), [typed("it", "y")]);
    assert!(!warns(&mut harness));
    harness.command('z');
    harness.command('z');
    assert!(harness.written("it").starts_with("abandon"));
    assert_eq!(harness.acted(), []);
    harness.command('a');
    harness.key("Backspace");
    assert_eq!(harness.acted(), [typed("it", "")]);
    assert!(!warns(&mut harness));
}

#[test]
fn what_the_page_puts_in_place_of_a_phrase_is_no_part_of_one() {
    let mut harness = in_field(says(""));
    harness.pastes(PHRASE);
    assert!(warns(&mut harness));
    harness.show(says("x"));
    assert!(!warns(&mut harness));
    harness.types("y");
    assert_eq!(harness.written("it"), "xy");
    assert_eq!(harness.acted(), [typed("it", "xy")]);
}

#[test]
fn a_recovery_phrase_is_known_among_other_words_and_by_its_last_letter() {
    for (before, after) in [
        ("", ""),
        ("these: ", ""),
        ("", " are mine"),
        ("my", ""),
        ("", "."),
        ("\"", "\""),
        ("phrase:", ""),
    ] {
        let mut harness = in_field(says(before));
        harness.key("End");
        harness.pastes(&format!("{PHRASE}{after}"));
        assert!(warns(&mut harness), "{before}{after}");
        assert_eq!(harness.acted(), [], "{before}{after}");
    }
    let mut harness = in_field(says(""));
    harness.pastes(&PHRASE.to_uppercase().replace(' ', "\n "));
    assert!(warns(&mut harness));
    assert_eq!(harness.acted(), []);
    for between in [", ", " - ", "-", " 2. "] {
        let mut harness = in_field(says(""));
        harness.pastes(&PHRASE.replace(' ', between));
        assert!(warns(&mut harness), "{between}");
        assert_eq!(harness.acted(), [], "{between}");
    }
    // By hand it is one with the last letter.
    let mut harness = in_field(says(""));
    harness.types(PHRASE);
    let last = harness.acted().pop();
    assert_eq!(
        last,
        Some(typed("it", PHRASE.strip_suffix('t').expect("t")))
    );
    assert!(warns(&mut harness));
    // One that has no room is not put in, not even a part of it.
    let mut harness = in_field(changed(|field| field.most = 40));
    harness.pastes(PHRASE);
    assert_eq!(harness.written("it"), "");
    // It does not say that it keeps quiet from now on: it does not.
    assert!(says_of_phrase(&mut harness, "It has no room in this field"));
    assert_eq!(harness.acted(), []);
    harness.types("a");
    assert_eq!(harness.acted(), [typed("it", "a")]);
    assert!(!warns(&mut harness));
    // Where one is in the field, that is what it goes on saying.
    let mut harness = in_field(changed(|field| field.most = 100));
    harness.pastes(PHRASE);
    harness.pastes(PHRASE);
    assert!(says_of_phrase(
        &mut harness,
        "Nothing more of this field goes"
    ));
    assert_eq!(harness.written("it"), PHRASE);
    // The page put it there.
    let mut harness = in_field(says(PHRASE));
    harness.key("Enter");
    assert_eq!(harness.acted(), []);
    assert!(warns(&mut harness));
}

#[test]
fn eleven_words_or_a_wrong_checksum_are_no_phrase() {
    let mut harness = in_field(says(""));
    let eleven = PHRASE.trim_end_matches(" about");
    harness.pastes(eleven);
    harness.command('a');
    let wrong = format!("{eleven} abandon");
    harness.pastes(&wrong);
    assert_eq!(harness.acted(), [typed("it", eleven), typed("it", &wrong)]);
}

#[test]
fn letters_are_letters_in_a_field_and_its_keys_are_its_own() {
    let page = Thing::column("root").holding([
        Thing::field("it", "Search", "ab"),
        Thing::slider("slider", "How loud", 5.0, [0.0, 10.0, 1.0]),
    ]);
    let mut harness = in_field(page);
    harness.key("End");
    for key in ["ArrowLeft", "Home", "End", " ", "ArrowUp"] {
        harness.key(key);
    }
    assert_eq!(harness.written("it"), "ab ");
    assert_eq!(harness.acted(), [typed("it", "ab ")]);
    // What the window has shortcuts for gets there as well.
    let behind = harness.keys_behind.lock().expect("no panic").clone();
    assert_eq!(behind.len(), 6);
}

#[test]
fn a_field_is_as_large_as_it_says_and_never_too_small_to_be_used() {
    let field = |key: &str| Thing::field(key, "Search", "");
    let size = |harness: &mut PageHarness, key: &str| {
        let [_, _, width, height] = harness.bounds(key);
        [width, height]
    };
    let things = || {
        Thing::column("root").filling().gap(10.0).holding([
            field("own"),
            field("said").sized(220.0, 44.0),
            field("small").sized(5.0, 5.0),
            Thing::row("row").filling().holding([
                Thing::button("beside", parties_plugin_api::page::Weight::Normal, "Go").wide(100.0),
                field("rest"),
            ]),
            Thing::stack("stack").holding([field("in stack")]),
        ])
    };
    let mut harness = PageHarness::new(things());
    assert_eq!(size(&mut harness, "own"), [800.0, 40.0]);
    assert_eq!(size(&mut harness, "said"), [220.0, 44.0]);
    assert_eq!(size(&mut harness, "small"), [96.0, 28.0]);
    assert_eq!(size(&mut harness, "rest"), [700.0, 40.0]);
    assert_eq!(size(&mut harness, "in stack"), [220.0, 40.0]);
    // It does not grow with what is in it.
    harness.click("in stack");
    harness.types("a text that is longer than the field it is written in");
    assert_eq!(size(&mut harness, "in stack"), [220.0, 40.0]);
    let touch = Begins {
        touch: true,
        ..Begins::default()
    };
    let mut harness = PageHarness::with(things(), touch);
    for (key, high) in [("own", 44.0), ("said", 44.0), ("small", 44.0)] {
        assert_eq!(size(&mut harness, key)[1], high, "{key}");
    }
}

#[test]
fn a_field_looks_as_those_of_the_client_and_as_its_style_says() {
    let tokens = Tokens::for_light(LightId::default());
    let mut harness = PageHarness::new(says("words"));
    assert_eq!(harness.fill("it"), Some(tokens.field.fill));
    let ink = |harness: &mut PageHarness, words: &str| {
        let quads = harness.quads();
        quads.iter().find_map(|quad| match &quad.content {
            QuadContent::Text { text, style, .. } if text == words => Some(style.color),
            _ => None,
        })
    };
    assert_eq!(ink(&mut harness, "words"), Some(tokens.text));
    let half = |color: lurq::node::color::Color| {
        color.with_alpha((f32::from(color.a()) * 0.5).round() as u8)
    };
    let faded = Thing::field("it", "Search", "words").styled(|style| style.opacity = 0.5);
    harness.show(Thing::column("root").holding([faded]));
    assert_eq!(harness.fill("it"), Some(half(tokens.field.fill)));
    let styled = Thing::field("it", "Search", "words")
        .filled(parties_plugin_api::page::ThemeColor::Good)
        .ink(parties_plugin_api::page::ThemeColor::Accent)
        .styled(|style| style.opacity = 0.5);
    harness.show(Thing::column("root").holding([styled]));
    assert_eq!(harness.fill("it"), Some(half(tokens.online)));
    assert_eq!(ink(&mut harness, "words"), Some(half(tokens.accent)));
}

#[test]
fn what_is_written_outlasts_pages_and_another_place_and_not_the_field() {
    let root = |things: Vec<Thing>| Thing::column("root").holding(things);
    let field = || Thing::field("it", "Search", "");
    let other = || Thing::field("other", "Address", "");
    let mut harness = in_field(root(vec![field(), other()]));
    harness.types("abcd");
    harness.key("ArrowLeft");
    // Elsewhere in the same parent, and looking otherwise.
    harness.show(root(vec![Thing::row("new"), other(), field().wide(300.0)]));
    assert_eq!(harness.focused().as_deref(), Some("it"));
    harness.types("x");
    assert_eq!(harness.written("it"), "abcxd");
    assert_eq!(harness.written("other"), "");
    // In another parent it is the same text, and the keyboard goes with it.
    harness.show(root(vec![
        Thing::row("new").filling().holding([field()]),
        other(),
    ]));
    assert_eq!(harness.written("it"), "abcxd");
    assert_eq!(harness.focused().as_deref(), Some("it"));
    // Gone and back before the window draws: it begins anew.
    harness.put(root(vec![other()]));
    harness.put(root(vec![field(), other()]));
    harness.pass();
    assert_eq!(harness.written("it"), "");
    harness.click("it");
    harness.types("zz");
    harness.show(root(vec![other()]));
    assert_eq!(harness.focused().as_deref(), Some("other"));
    harness.show(root(vec![field(), other()]));
    assert_eq!(harness.written("it"), "");
}

/// For the window nothing changed, and nothing is drawn anew: so what is drawn has
/// to be the new one already.
#[test]
fn a_field_that_went_and_came_back_between_two_frames_can_be_written_in() {
    let page = |things: Vec<Thing>| Thing::column("root").holding(things);
    let mut harness = in_field(says(""));
    harness.types("old");
    harness.acted();
    harness.put(page(Vec::new()));
    harness.put(says(""));
    harness.pass();
    assert_eq!(harness.written("it"), "");
    harness.types("s");
    assert_eq!(harness.written("it"), "s");
    assert_eq!(harness.acted(), [typed("it", "s")]);
    harness.show(says("page"));
    assert_eq!(harness.written("it"), "page");
}

#[test]
#[cfg(feature = "mcp")]
fn a_field_is_called_by_its_name_or_its_label() {
    let called = |harness: &mut PageHarness| {
        let field = harness.tree.get_element_by_id_mut("in page:it-field")?;
        field.description("a11y_name")
    };
    let mut harness = PageHarness::new(says(""));
    assert_eq!(called(&mut harness).as_deref(), Some("Search"));
    let named = Thing::field("it", "Search", "").named("Search for music");
    harness.show(Thing::column("root").holding([named]));
    assert_eq!(called(&mut harness).as_deref(), Some("Search for music"));
}
