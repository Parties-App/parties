//! The texts of a page: in our typography, and what is made of the messages of
//! its plugin before anybody reads them.

mod common;

use common::page::{Begins, PageHarness};
use parties_plugin_api::{
    limits::{MAX_PAGE_TEXT_CHARS, MAX_PAGE_TEXT_LEN},
    page::{Element, TextAlign, TextRole},
};
use parties_ui::{
    fixtures::plugin_pages::{Thing, message, plain},
    theme::{TextRole as Ours, TypeScale},
};

const ROLES: [(TextRole, Ours); 8] = [
    (TextRole::Title, Ours::HeadingLarge),
    (TextRole::Heading, Ours::Title),
    (TextRole::Body, Ours::Body),
    (TextRole::Strong, Ours::BodyStrong),
    (TextRole::Label, Ours::Label),
    (TextRole::Detail, Ours::Detail),
    (TextRole::Caption, Ours::Caption),
    (TextRole::Number, Ours::BodyStrong),
];

/// Height of one line.
fn line(role: Ours, scale: TypeScale) -> f32 {
    let style = role.style_in(scale);
    (style.font_size * style.line_height).round()
}

fn told(key: &str, id: &str) -> Thing {
    Thing::words(key, TextRole::Body, 0, message(id))
}

fn with(root: Thing, messages: &[(&str, &str)]) -> PageHarness {
    let messages = messages
        .iter()
        .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()));
    let begins = Begins {
        messages: messages.collect(),
        ..Begins::default()
    };
    PageHarness::with(root, begins)
}

#[test]
fn every_role_is_one_of_ours_on_both_layouts() {
    let page = || {
        let texts = ROLES.map(|(role, _)| Thing::line(format!("{role:?}"), role, "Words"));
        Thing::column("root").holding(texts)
    };
    let heights = |touch, scale| {
        let mut harness = PageHarness::with(
            page(),
            Begins {
                touch,
                ..Begins::default()
            },
        );
        for (role, ours) in ROLES {
            let [_, _, _, height] = harness.bounds(&format!("{role:?}"));
            assert_eq!(height, line(ours, scale), "{role:?} {scale:?}");
        }
    };
    heights(false, TypeScale::Desktop);
    heights(true, TypeScale::Phone);
}

#[test]
fn a_text_has_the_lines_it_is_given_and_lies_where_it_is_to() {
    let long = "words that go on and on and need some lines when there is little room for them";
    let page = |lines| {
        let text = parties_ui::fixtures::plugin_pages::plain(long);
        Thing::row("root").holding([Thing::words("it", TextRole::Body, lines, text).wide(150.0)])
    };
    let line = line(Ours::Body, TypeScale::Desktop);
    for (lines, high) in [(1, 1.0), (2, 2.0), (3, 3.0)] {
        assert_eq!(PageHarness::new(page(lines)).bounds("it")[3], high * line);
    }
    assert!(PageHarness::new(page(0)).bounds("it")[3] >= 4.0 * line);

    use lurq::layout::{quad::QuadContent, text_style::TextAlign as Drawn};
    for (align, drawn) in [
        (TextAlign::Start, Drawn::Left),
        (TextAlign::Center, Drawn::Center),
        (TextAlign::End, Drawn::Right),
    ] {
        let text = Thing::line("it", TextRole::Body, "short")
            .wide(200.0)
            .changed(|element| {
                if let Element::Text(label) = element {
                    label.align = align;
                }
            });
        let mut harness = PageHarness::new(Thing::row("root").holding([text]));
        let is_so = harness.quads().iter().any(|quad| {
            matches!(&quad.content, QuadContent::Text { text, style, .. }
                if text == "short" && style.text_align == drawn)
        });
        assert!(is_so, "{align:?}");
    }
}

#[test]
fn a_message_is_told_and_one_that_is_missing_says_which() {
    let page = Thing::column("root").holding([
        told("it", "won"),
        told("missing", "no-such-message"),
        Thing::button("press", parties_plugin_api::page::Weight::Normal, "").changed(|element| {
            if let Element::Button(button) = element {
                button.label = message("skip");
            }
        }),
    ]);
    let mut harness = with(page, &[("won", "Nora won"), ("skip", "Skip")]);
    assert_eq!(harness.text("it"), "Nora won");
    assert_eq!(harness.text("missing"), "{no-such-message}");
    assert_eq!(harness.text("press"), "Skip");
}

#[test]
fn what_a_message_became_is_made_readable_before_it_is_cut() {
    // Nothing of what is left out counts: the last letter is still there.
    let hidden = format!("{}end", "a\u{202E}".repeat(MAX_PAGE_TEXT_CHARS - 3));
    let page = Thing::column("root").holding([told("it", "hidden"), told("lines", "lines")]);
    let page = page.holding([
        Thing::button("one", parties_plugin_api::page::Weight::Normal, "").changed(|element| {
            if let Element::Button(button) = element {
                button.label = message("lines");
            }
        }),
    ]);
    let mut harness = with(page, &[("hidden", &hidden), ("lines", "one\r\ntwo\u{7}")]);
    let text = harness.text("it");
    assert_eq!(text.chars().count(), MAX_PAGE_TEXT_CHARS);
    assert!(text.ends_with("end") && !text.contains('\u{202E}'));
    assert_eq!(harness.text("lines"), "one\ntwo");
    // What stands on a button has one line.
    assert_eq!(harness.text("one"), "one two");
}

#[test]
fn a_text_is_never_cut_inside_what_people_see_as_one() {
    // A family is five characters that are seen as one.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let long = format!("{}{family}{family}", "a".repeat(MAX_PAGE_TEXT_CHARS - 7));
    let mut harness = with(
        Thing::column("root").holding([told("it", "long")]),
        &[("long", &long)],
    );
    let text = harness.text("it");
    assert_eq!(
        text,
        format!("{}{family}", "a".repeat(MAX_PAGE_TEXT_CHARS - 7))
    );
}

#[test]
fn all_texts_of_a_page_together_have_a_bound() {
    // Each letter has four bytes, so a page of these texts is over it soon.
    let long = "\u{1F600}".repeat(MAX_PAGE_TEXT_CHARS);
    let texts = (0..100).map(|at| told(&format!("text {at}"), "long"));
    let mut harness = with(Thing::scroll("root").holding(texts), &[("long", &long)]);
    let lengths: Vec<_> = (0..100)
        .map(|at| harness.text(&format!("text {at}")).len())
        .collect();
    assert_eq!(lengths[0], long.len());
    let all: usize = lengths.iter().sum();
    assert!(
        all <= MAX_PAGE_TEXT_LEN && all + 4 > MAX_PAGE_TEXT_LEN,
        "{all}"
    );
    // The first ones are whole, and one is cut between two letters.
    assert_eq!(
        lengths
            .iter()
            .filter(|length| **length == long.len())
            .count(),
        65
    );
    assert_eq!(lengths[99], 0);
}

#[test]
fn a_message_that_stays_is_not_told_again() {
    let page = |round: u32| {
        let title = Thing::line("title", TextRole::Body, &round.to_string());
        Thing::column("root").holding([title, told("it", "won")])
    };
    let mut harness = with(page(1), &[("won", "Nora won"), ("lost", "Nora lost")]);
    harness.show(page(2));
    let lost = Thing::column("root").holding([told("it", "lost")]);
    harness.show(lost);
    let asked = harness.texts.asked.lock().expect("no panic").clone();
    assert_eq!(asked, ["won", "lost"]);
    assert_eq!(harness.text("it"), "Nora lost");
}

#[test]
fn a_text_that_was_left_out_comes_when_there_is_room() {
    let long = "\u{1F600}".repeat(MAX_PAGE_TEXT_CHARS);
    let page = |many: usize| {
        let texts = (0..many).map(|at| told(&format!("text {at}"), "long"));
        Thing::scroll("root")
            .holding(texts)
            .holding([told("last", "won")])
    };
    let mut harness = with(page(80), &[("long", &long), ("won", "Nora won")]);
    assert_eq!(harness.text("last"), "");
    harness.show(page(3));
    assert_eq!(harness.text("last"), "Nora won");
}

#[test]
fn another_language_makes_all_texts_anew() {
    let page = Thing::column("root").holding([
        told("it", "won"),
        Thing::line("title", TextRole::Body, "as it is"),
    ]);
    let mut harness = with(page, &[("won", "Nora won")]);
    let other = parties_ui::fixtures::plugin_pages::Told {
        messages: [("won".to_owned(), "Nora ganhou".to_owned())].into(),
        ..Default::default()
    };
    harness.board.set_texts(std::sync::Arc::new(other));
    harness.pass();
    assert_eq!(harness.text("it"), "Nora ganhou");
    assert_eq!(harness.text("title"), "as it is");
}

/// Reads as much of its files as one text can, and says little.
struct Costly(std::sync::atomic::AtomicUsize);

impl parties_ui::components::plugin_page::PageTexts for Costly {
    fn tell(
        &self,
        _text: &parties_plugin_api::page::Text,
        to: &mut dyn std::fmt::Write,
    ) -> Option<parties_plugin_api::Spent> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        to.write_str("x").ok()?;
        Some(parties_plugin_api::Spent {
            source: parties_plugin_api::limits::MAX_TEXT_SOURCE_LEN,
            ..Default::default()
        })
    }
}

#[test]
fn only_so_much_of_the_files_is_read_for_one_page() {
    let texts = (0..500).map(|at| told(&format!("text {at}"), "any"));
    let mut harness = with(Thing::scroll("root").holding(texts), &[]);
    let costly = std::sync::Arc::new(Costly(Default::default()));
    harness.board.set_texts(std::sync::Arc::clone(&costly) as _);
    harness.pass();
    assert_eq!(costly.0.load(std::sync::atomic::Ordering::Relaxed), 64);
    assert_eq!(
        (harness.text("text 63"), harness.text("text 64")),
        ("x".to_owned(), String::new())
    );
}

/// Writes on until it is told to stop.
struct Endless(std::sync::atomic::AtomicUsize);

impl parties_ui::components::plugin_page::PageTexts for Endless {
    fn tell(
        &self,
        _text: &parties_plugin_api::page::Text,
        to: &mut dyn std::fmt::Write,
    ) -> Option<parties_plugin_api::Spent> {
        let written = (0..100_000).take_while(|_| to.write_char('x').is_ok());
        let written = written.count();
        self.0.store(written, std::sync::atomic::Ordering::Relaxed);
        Some(parties_plugin_api::Spent::default())
    }
}

#[test]
fn a_message_that_does_not_end_is_stopped() {
    let mut harness = with(Thing::column("root").holding([told("it", "any")]), &[]);
    let endless = std::sync::Arc::new(Endless(Default::default()));
    harness
        .board
        .set_texts(std::sync::Arc::clone(&endless) as _);
    harness.pass();
    assert_eq!(harness.text("it").len(), MAX_PAGE_TEXT_CHARS);
    let written = endless.0.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(written, parties_plugin_api::limits::MAX_TEXT_CHARS);
}

#[test]
fn one_line_is_one_line_whatever_breaks_are_in_the_text() {
    let breaks = ["\n", "\r\n", "\u{2028}", "\u{2029}"];
    let lines = breaks.map(|line_break| {
        let text = ["a", "b", "c", "d"].join(line_break);
        Thing::line(line_break.escape_debug().to_string(), TextRole::Body, &text)
    });
    let page = Thing::column("root").holding(lines).holding([
        Thing::line("one", TextRole::Body, "a"),
        Thing::words("two", TextRole::Body, 2, plain("a\nb\nc\nd")),
        Thing::words("all", TextRole::Body, 0, plain("a\nb\nc\nd")),
    ]);
    let mut harness = PageHarness::new(page);
    let high = harness.bounds("one")[3];
    for line_break in breaks {
        let key = line_break.escape_debug().to_string();
        assert_eq!(harness.bounds(&key)[3], high, "{key}");
        // And that there is more is seen.
        assert_eq!(harness.text(&key), "a\u{2026}");
    }
    assert_eq!(harness.bounds("two")[3], 2.0 * high);
    assert_eq!(harness.bounds("all")[3], 4.0 * high);
}
