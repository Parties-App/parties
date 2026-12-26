//! The licences of what others made, from the row in "About" to the last
//! line of a text.

mod common;

use std::sync::Arc;

use common::{
    audit,
    looks::{SIZES, cut, has_icon, ids, ink, look, texts},
    own::{me, page, page_at},
    phone::Phone,
};
use parties_ui::{
    Command,
    components::icon::Icon,
    fixtures::app::licences::{BAREST, LONGEST, WITHOUT_TEXT, book, brought, endless, many, part},
    model::{Confirm, LicenceBook, LicencePart, LicenceText, Licences, Prompt, ShellState},
    theme::Tokens,
};

/// The most rows that are built of a list, whatever its length, and of the
/// page of an entry.
const ROWS: usize = 30;
const PARAGRAPHS: usize = 40;

fn tokens(phone: &Phone) -> Tokens {
    Tokens::for_light(phone.window.model.light())
}

fn with(book: LicenceBook) -> ShellState {
    let mut state = brought(me());
    state.app.licences = Some(Licences::Read(Arc::new(book)));
    state
}

/// The list over "About".
fn list_at(state: ShellState, size: (u32, u32)) -> Phone {
    let mut phone = page_at(state, "about", size);
    phone.sent();
    phone.press("phone-about-licences");
    phone
}

fn list(state: ShellState) -> Phone {
    list_at(state, common::phone::SIZE)
}

/// The page of the entry `place` of `book` over the list.
fn entry_at(book: LicenceBook, place: usize, size: (u32, u32)) -> Phone {
    let mut phone = list_at(with(book), size);
    phone.press(&format!("phone-licence-{place}"));
    phone
}

fn entry(book: LicenceBook, place: usize) -> Phone {
    entry_at(book, place, common::phone::SIZE)
}

/// A file with the entry `part` alone.
fn only(part: LicencePart) -> LicenceBook {
    LicenceBook {
        own: LicenceText::of("own").into(),
        parts: vec![part],
    }
}

/// The entries whose rows are built, from the top down.
fn built(phone: &Phone) -> Vec<usize> {
    let number = |id: String| id["phone-licence-".len()..].parse().ok();
    let ids = ids(phone, "phone-licence-").into_iter();
    ids.filter_map(number).collect()
}

/// Scrolls the panel `id` by `by`.
fn scroll(phone: &mut Phone, id: &str, by: f32) {
    let (x, y, width, height) = phone.bounds(id);
    phone.scroll((x + width / 2.0, y + height / 2.0), by);
}

// --- The way there ---

#[test]
fn about_has_a_row_only_where_the_host_brings_the_file() {
    let phone = &mut page(me(), "about");
    assert!(!phone.exists("phone-about-licences"));
    phone.change(|state| *state = brought(state.clone()));
    let (_, _, _, height) = phone.bounds("phone-about-licences");
    assert_eq!(height, 52.0);
    assert_eq!(texts(phone, "phone-about-licences")[0], "Licences");
    let muted = tokens(phone).text_muted;
    assert!(has_icon(phone, "phone-about-licences", Icon::Next, muted));
}

#[test]
fn the_row_has_the_file_read_and_the_pages_are_told_as_no_other() {
    let mut phone = list(brought(me()));
    assert_eq!(phone.title(), "Licences");
    // The page of the settings stays the one of "About".
    assert_eq!(phone.sent(), [Command::ReadLicences]);
    phone.press("phone-licence-0");
    assert_eq!(phone.title(), "Inter");
    assert_eq!(phone.sent(), []);
    assert!(phone.back());
    assert_eq!(phone.title(), "Licences");
    assert!(phone.back());
    assert_eq!(phone.title(), "About");
    assert!(phone.back());
    assert_eq!(phone.title(), "You");
    assert_eq!(phone.sent(), []);
}

#[test]
fn the_second_tap_opens_nothing_of_the_page_it_led_to() {
    let mut phone = page(with(many(40)), "about");
    let (x, y, width, height) = phone.bounds("phone-about-licences");
    let at = (x + width / 2.0, y + height / 2.0);
    phone.touch(at);
    phone.advance(200);
    phone.touch(at);
    phone.settle();
    assert_eq!(phone.title(), "Licences");
}

#[test]
fn a_link_that_is_opened_over_an_entry_leaves_it_where_it_was() {
    let mut phone = entry(book(), 0);
    scroll(&mut phone, "phone-licence", 600.0);
    let before = texts(&phone, "phone-licence");
    let asked = parties_ui::fixtures::glass_join(&parties_ui::fixtures::Pictures::none());
    phone.change(|state| state.join = asked.join);
    assert!(phone.exists("phone-join-page"));
    assert!(phone.back());
    assert!(!phone.exists("phone-join-page"));
    assert_eq!(phone.title(), "Inter");
    assert_eq!(texts(&phone, "phone-licence"), before);
}

#[test]
fn a_question_over_an_entry_is_answered_before_the_page_is_left() {
    let mut phone = entry(book(), 0);
    phone.change(|state| state.prompt = Some(Prompt::Confirm(Confirm::leave("Night Shift"))));
    assert!(phone.exists("phone-question"));
    // "Back" of the system and the key do the same.
    phone.window.key("Escape");
    phone.settle();
    assert!(!phone.exists("phone-question"));
    assert_eq!(phone.title(), "Inter");
    phone.window.key("Escape");
    phone.settle();
    assert_eq!(phone.title(), "Licences");
}

// --- The list ---

#[test]
fn a_row_says_what_it_is_and_under_which_licence() {
    let mut phone = list(with(book()));
    let tokens = tokens(&phone);
    let own = ["Parties", "The licence of this application"];
    assert_eq!(texts(&phone, "phone-licence-own")[..2], own);
    let title = texts(&phone, "phone-licences-others");
    assert_eq!(title, ["Made by others", "4"]);
    let row = texts(&phone, "phone-licence-0");
    assert_eq!(row[..2], ["Inter", "4.1 \u{b7} OFL-1.1"]);
    assert_eq!(
        ink(&mut phone, "phone-licence-0")[..2],
        [tokens.text, tokens.text_muted]
    );
    // One without a version has its licence alone.
    let bare = texts(&phone, &format!("phone-licence-{BAREST}"));
    assert_eq!(bare[..2], ["A table of numbers", "Public domain"]);
    // And one that names no licence its version.
    let mut unnamed = book();
    unnamed.parts[0].licence.clear();
    let unnamed = texts(&list(with(unnamed)), "phone-licence-0");
    assert_eq!(unnamed[..2], ["Inter", "4.1"]);

    // Where the drawing has them.
    let (_, top, ..) = phone.bounds("phone-licences");
    let at = |phone: &mut Phone, id: &str| {
        let (_, y, _, height) = phone.bounds(id);
        (y - top, height)
    };
    assert_eq!(at(&mut phone, "phone-licence-own"), (8.0, 56.0));
    assert_eq!(at(&mut phone, "phone-licences-others"), (64.0, 32.0));
    assert_eq!(at(&mut phone, "phone-licence-0"), (96.0, 56.0));
    assert_eq!(at(&mut phone, "phone-licence-3"), (264.0, 56.0));
}

#[test]
fn a_file_without_an_entry_has_the_own_licence_alone() {
    let phone = &mut list(with(many(0)));
    assert!(phone.exists("phone-licence-own"));
    assert!(!phone.exists("phone-licences-others"));
    assert_eq!(built(phone), [] as [usize; 0]);
    let one = &mut list(with(many(1)));
    assert_eq!(texts(one, "phone-licences-others"), ["Made by others", "1"]);
    assert_eq!(built(one), [0]);
}

#[test]
fn of_six_hundred_entries_those_near_the_view_are_built() {
    let mut phone = list(with(many(600)));
    let mut most = 0;
    let mut seen = Vec::new();
    // The view is some 640 high, the list 33 696.
    for _ in 0..70 {
        let rows = built(&phone);
        most = most.max(rows.len());
        seen.extend(rows);
        scroll(&mut phone, "phone-licences", 500.0);
    }
    assert!(most < ROWS, "{most} rows are built");
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, (0..600).collect::<Vec<_>>());
    let last = phone.bounds("phone-licence-599");
    let panel = phone.bounds("phone-licences");
    let end = panel.1 + panel.3 - (last.1 + last.3);
    assert!((end - 8.0).abs() < 1.0, "{end} under the last");
}

#[test]
fn the_list_is_where_it_was_after_an_entry() {
    let mut phone = list(with(many(600)));
    scroll(&mut phone, "phone-licences", 9000.0);
    let rows = built(&phone);
    let place = rows[rows.len() / 2];
    let id = format!("phone-licence-{place}");
    let before = phone.bounds(&id);
    phone.press(&id);
    assert_eq!(phone.title(), format!("library-{place}"));
    assert!(phone.back());
    assert_eq!(phone.bounds(&id), before);
}

#[test]
fn the_keyboard_goes_through_the_rows_as_one_stop() {
    let mut phone = list(with(many(600)));
    let mut tab = |key: &str| {
        phone.window.key(key);
        phone.settle();
        phone.window.focused().unwrap_or_default()
    };
    let mut reached = tab("Tab");
    for _ in 0..12 {
        if reached == "phone-licence-own" {
            break;
        }
        reached = tab("Tab");
    }
    assert_eq!(reached, "phone-licence-own");
    // The title is none of the rows.
    assert_eq!(tab("ArrowDown"), "phone-licence-0");
    assert_eq!(tab("End"), "phone-licence-599");
    assert!(!tab("Tab").starts_with("phone-licence"));
}

// --- An entry ---

#[test]
fn an_entry_says_all_that_is_known_of_it() {
    let mut phone = entry(book(), LONGEST);
    let all = book();
    let part = &all.parts[LONGEST];
    let value = |phone: &mut Phone, name: &str| {
        let id = format!("phone-licence-{name}-value");
        phone.window.text(&id)
    };
    assert_eq!(phone.title(), part.name);
    assert_eq!(value(&mut phone, "name"), part.name);
    assert_eq!(
        value(&mut phone, "version"),
        *part.version.as_ref().unwrap()
    );
    assert_eq!(value(&mut phone, "terms"), part.licence);
    assert_eq!(value(&mut phone, "authors"), part.authors.join(", "));
    assert_eq!(
        value(&mut phone, "part-of"),
        *part.part_of.as_ref().unwrap()
    );
    let source = part.source.clone().unwrap();
    assert_eq!(value(&mut phone, "source"), source);
    // The address has no space to wrap at, and is whole all the same.
    let (_, _, _, height) = phone.bounds("phone-licence-source-value");
    assert!(height >= 40.0, "{height}");
    assert_eq!(texts(&phone, "phone-licence-text-1"), ["Text 1 of 5"]);
}

#[test]
fn nothing_that_is_not_known_has_a_row() {
    let mut phone = entry(book(), BAREST);
    for missing in ["name", "version", "authors", "part-of", "source"] {
        let id = format!("phone-licence-{missing}");
        assert!(!phone.exists(&id), "{missing}");
    }
    assert!(phone.exists("phone-licence-terms"));
    // One text has no number.
    assert!(!phone.exists("phone-licence-text-1"));
    assert!(phone.back());

    phone.press(&format!("phone-licence-{WITHOUT_TEXT}"));
    assert_eq!(
        phone.window.text("phone-licence-no-text"),
        "Its text is missing in this copy of Parties."
    );
}

#[test]
fn the_own_licence_is_its_text_alone() {
    let mut phone = list(with(book()));
    phone.press("phone-licence-own");
    assert_eq!(phone.title(), "Parties");
    assert_eq!(ids(&phone, "phone-licence-"), [] as [String; 0]);
    let words = texts(&phone, "phone-licence");
    assert_eq!(words[0], "MIT License");
    assert!(words[2].starts_with("Permission is hereby granted, free of charge, to any person"));
}

#[test]
fn a_text_stands_as_the_drawing_has_it() {
    let text = "                        In the middle\n\n1. A point.\n\n     Moved in, a little, \
                and long enough to go on in another line of the page.";
    let phone = &mut entry(only(part("short", "1", "", &[text])), 0);
    let panel = phone.bounds("phone-licence");
    let body = tokens(phone).text_body;
    let nodes = audit::nodes(&phone.window.tree);
    let place = |words: &str| {
        let is_it = |node: &&audit::Node| {
            let text = node.text.as_deref();
            text.is_some_and(|text| text.starts_with(words))
        };
        let node = nodes.iter().find(is_it).unwrap();
        let rect = node.rect;
        (rect.x - panel.0, rect.y - panel.1, rect.w, rect.h)
    };
    let title = place("In the middle");
    let point = place("1. A point.");
    let moved = place("Moved in");
    // The version is 4 under the edge and 52 high, and a line follows it.
    assert_eq!(title, (16.0, 4.0 + 52.0 + 1.0 + 12.0, panel.2 - 32.0, 20.0));
    assert_eq!((point.0, point.1), (16.0, title.1 + 20.0 + 12.0));
    assert_eq!((moved.0, moved.1), (16.0 + 24.0, point.1 + 20.0 + 12.0));
    assert_eq!((moved.2, moved.3), (panel.2 - 32.0 - 24.0, 40.0));
    assert!(ink(phone, "phone-licence").ends_with(&[body, body, body]));
}

#[test]
fn a_long_text_is_built_only_near_the_view_and_shown_to_its_end() {
    let mut phone = entry(book(), LONGEST);
    let mut most = 0;
    let mut seen: Vec<String> = Vec::new();
    let mut is_new = true;
    for _ in 0..200 {
        let here = texts(&phone, "phone-licence");
        most = most.max(here.len());
        is_new = here.iter().any(|text| !seen.contains(text));
        for text in here {
            if !seen.contains(&text) {
                seen.push(text);
            }
        }
        scroll(&mut phone, "phone-licence", 400.0);
    }
    assert!(!is_new, "it did not come to its end");
    assert!(most < PARAGRAPHS, "{most} texts are built");
    assert!(seen.len() > 2 * PARAGRAPHS, "{} texts in all", seen.len());
    // The last of its texts is the Apache License again.
    let end = texts(&phone, "phone-licence").pop().unwrap();
    assert!(end.ends_with("limitations under the License."), "{end}");
    for number in 1..=5 {
        assert!(seen.contains(&format!("Text {number} of 5")), "{number}");
    }
}

/// A real file has a text of 472 kilobytes.
#[test]
fn of_half_a_megabyte_only_what_is_near_the_view_is_laid_out() {
    let mut phone = entry(only(endless(500_000)), 0);
    let mut most = 0;
    let mut look = |phone: &Phone| most = most.max(texts(phone, "phone-licence").len());
    look(&phone);
    for _ in 0..30 {
        scroll(&mut phone, "phone-licence", 700.0);
        look(&phone);
    }
    // To its end at once, as nobody can with a finger.
    for _ in 0..4 {
        scroll(&mut phone, "phone-licence", 1.0e7);
        look(&phone);
    }
    assert!(most < PARAGRAPHS, "{most} texts are laid out");
    let end = texts(&phone, "phone-licence").pop().unwrap();
    assert!(end.starts_with("THE SOFTWARE IS PROVIDED"), "{end}");
    let (_, top, _, height) = phone.bounds("phone-licence");
    let nodes = audit::nodes(&phone.window.tree);
    let last = nodes
        .iter()
        .rev()
        .find(|node| node.is_text() && node.text.as_ref() == Some(&end));
    let last = last.unwrap().rect;
    assert!(
        last.y > top && last.y + last.h <= top + height,
        "it is whole"
    );
}

#[test]
fn an_entry_begins_at_its_top_each_time() {
    let mut phone = entry(book(), 0);
    let top = texts(&phone, "phone-licence");
    scroll(&mut phone, "phone-licence", 900.0);
    assert_ne!(texts(&phone, "phone-licence"), top);
    assert!(phone.back());
    phone.press("phone-licence-0");
    assert_eq!(texts(&phone, "phone-licence"), top);
}

/// The page that is left is drawn for as long as it goes, with its own title.
/// That the next entry does not become its title is not shown here: no tap
/// opens one before this page is gone.
#[test]
fn a_page_that_goes_keeps_its_title_until_it_is_gone() {
    let mut phone = list(with(book()));
    phone.with_motion();
    phone.press("phone-licence-0");
    phone.window.click("phone-back");
    phone.advance(60);
    let titles = |phone: &Phone| -> Vec<String> {
        let nodes = audit::nodes(&phone.window.tree);
        let titles = nodes
            .iter()
            .filter(|node| node.id.as_deref() == Some("phone-title"));
        titles.filter_map(|node| node.text.clone()).collect()
    };
    assert!(titles(&phone).contains(&"Inter".to_owned()));
    phone.settle();
    assert!(!titles(&phone).contains(&"Inter".to_owned()));
}

#[test]
fn the_paragraph_at_the_top_stays_there_when_the_phone_is_turned() {
    let mut phone = entry(book(), 0);
    scroll(&mut phone, "phone-licence", 1500.0);
    let first = |phone: &mut Phone| {
        let (_, top, ..) = phone.bounds("phone-licence");
        let nodes = audit::nodes(&phone.window.tree);
        let texts = nodes.into_iter().filter(|node| {
            node.is_text() && node.rect.x > 0.0 && node.rect.y + node.rect.h > top + 1.0
        });
        let mut texts: Vec<_> = texts
            .filter(|node| node.text.as_ref().is_some_and(|text| text.len() > 40))
            .collect();
        texts.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        texts[0].text.clone().unwrap()
    };
    let before = first(&mut phone);
    phone.window.tree.resize(844, 390);
    phone.safe_area(common::looks::safe_area((844, 390)));
    assert_eq!(first(&mut phone), before);
    let (_, _, width, _) = phone.bounds("phone-licence");
    assert_eq!(width, 640.0);
}

// --- What it is called ---

// What an element is called is kept only for the tools that read the tree.
#[cfg(feature = "mcp")]
#[test]
fn a_row_and_a_part_are_called_by_all_they_say() {
    let called = |phone: &mut Phone, id: &str| {
        let element = phone.window.tree.get_element_by_id_mut(id).expect(id);
        element.description("a11y_name").unwrap_or_default()
    };
    let mut phone = list(with(book()));
    let row = called(&mut phone, "phone-licence-0");
    assert_eq!(row, "Inter, 4.1 \u{b7} OFL-1.1");
    phone.press("phone-licence-0");
    let version = called(&mut phone, "phone-licence-version");
    assert_eq!(version, "Version, 4.1");
    let source = called(&mut phone, "phone-licence-source");
    assert_eq!(source, "Source, https://rsms.me/inter/");
}

// --- How it looks ---

#[test]
fn every_page_fits_every_phone() {
    for size in SIZES {
        let mut about = page_at(brought(me()), "about", size);
        look(&mut about, &format!("about at {size:?}"), false);
        for failed in [false, true] {
            let mut phone = list_at(with(many(3)), size);
            phone.change(|state| {
                state.app.licences = Some(if failed {
                    Licences::Failed
                } else {
                    Licences::Reading
                });
            });
            look(&mut phone, &format!("failed: {failed} at {size:?}"), false);
        }
        for count in [0, 1, 600] {
            let mut phone = list_at(with(many(count)), size);
            look(&mut phone, &format!("{count} at {size:?}"), false);
        }
        let mut phone = list_at(with(book()), size);
        look(&mut phone, &format!("the list at {size:?}"), true);
        let under = texts(&phone, "phone-licences");
        for place in 0..4 {
            let mut phone = entry_at(book(), place, size);
            look(&mut phone, &format!("{place} at {size:?}"), true);
            // The page has whole what the head and the list under it cut.
            let mut cut = cut(&phone);
            cut.retain(|text| !under.contains(text));
            assert_eq!(cut, [] as [String; 0], "{place} at {size:?}");
        }
    }
}

#[test]
fn the_pages_hold_wider_texts() {
    let mut phone = page(brought(me()), "about");
    phone.wider_texts();
    look(&mut phone, "about", false);
    phone.press("phone-about-licences");
    phone.press("phone-licence-0");
    look(&mut phone, "an entry", false);
    phone.back();
    phone.change(|state| state.app.licences = Some(Licences::Failed));
    look(&mut phone, "failed", false);
}
