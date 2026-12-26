//! What the rows of a page are, and how high they are taken for before they
//! are laid out.

use super::{OpenLicence, PageRow, Stands, What, estimate, rows};
use crate::{
    fixtures::app::licences::{BAREST, LONGEST, WITHOUT_TEXT, book, part},
    model::{LicenceBlock, LicenceBook, LicencePart, LicenceText, Licences},
};

fn page(licence: OpenLicence) -> Vec<PageRow> {
    rows(licence, &Licences::Read(book().into()))
}

fn page_of(part: LicencePart) -> Vec<PageRow> {
    let book = LicenceBook {
        own: LicenceText::of("own").into(),
        parts: vec![part],
    };
    rows(OpenLicence::Part(0), &Licences::Read(book.into()))
}

/// The parts, by the end of their ids.
fn parts(rows: &[PageRow]) -> Vec<(&str, Stands)> {
    let part = |row: &PageRow| match row.what {
        What::Part { id, stands, .. } => Some((&id["phone-licence-".len()..], stands)),
        _ => None,
    };
    rows.iter().filter_map(part).collect()
}

#[test]
fn only_what_is_known_has_a_part() {
    let (beside, under) = (Stands::Beside, Stands::Under);
    let all = [
        ("name", under),
        ("version", beside),
        ("terms", beside),
        ("authors", under),
        ("part-of", beside),
        ("source", under),
    ];
    assert_eq!(parts(&page(OpenLicence::Part(LONGEST))), all);
    // The head shows a short name whole.
    assert_eq!(parts(&page(OpenLicence::Part(0))), all[1..]);
    assert_eq!(parts(&page(OpenLicence::Part(BAREST))), [("terms", beside)]);
    assert_eq!(parts(&page(OpenLicence::Own)), []);

    let named = |length: usize| page_of(part(&"n".repeat(length), "1", "", &["text"]));
    assert_eq!(parts(&named(24)), [("version", beside)]);
    assert_eq!(parts(&named(25)), [("name", under), ("version", beside)]);
}

#[test]
fn lines_part_what_is_known_and_the_texts() {
    let between = |rows: &[PageRow]| {
        let lines = rows.iter().filter(|row| row.what == What::Between);
        lines.count()
    };
    // Six parts and five texts.
    assert_eq!(between(&page(OpenLicence::Part(LONGEST))), 5 + 5);
    assert_eq!(between(&page(OpenLicence::Own)), 0);
    let nothing_known = LicencePart {
        version: None,
        ..part("n", "", "", &["one", "two"])
    };
    let page = page_of(nothing_known);
    let number = |number| What::Number { number, count: 2 };
    let words = |row: &PageRow| match &row.what {
        What::Set(text, block) => match &text.blocks[*block] {
            LicenceBlock::Paragraph { words, .. } => words.words.clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(page[0].what, number(1));
    assert_eq!(words(&page[1]), "one");
    assert_eq!(page[2].what, What::Between);
    assert_eq!(page[3].what, number(2));
    assert_eq!(words(&page[4]), "two");
}

#[test]
fn an_entry_without_a_text_says_so_and_one_text_has_no_number() {
    let missing = page(OpenLicence::Part(WITHOUT_TEXT));
    let last = missing.last().unwrap();
    assert_eq!(last.what, What::Nothing);
    let one = page(OpenLicence::Part(0));
    let has_number = one
        .iter()
        .any(|row| matches!(row.what, What::Number { .. }));
    assert!(!has_number);
    assert!(!one.iter().any(|row| row.what == What::Nothing));
}

#[test]
fn a_page_of_what_is_not_there_is_empty() {
    assert_eq!(page(OpenLicence::Part(99)), []);
    for licences in [Licences::Unread, Licences::Reading, Licences::Failed] {
        assert_eq!(rows(OpenLicence::Own, &licences), []);
    }
}

#[test]
fn a_paragraph_counts_as_the_lines_its_letters_take() {
    let high = |text: &str, width: f32| {
        let page = page_of(LicencePart {
            version: None,
            ..part("n", "", "", &[text, "another"])
        });
        estimate(&page[1], width)
    };
    // 334 inside the edges: fifty letters, or thirty-eight capitals.
    let width = 334.0 + 32.0;
    assert_eq!(high(&"a".repeat(50), width), 12.0 + 20.0 + 12.0);
    assert_eq!(high(&"a".repeat(51), width), 12.0 + 40.0 + 12.0);
    assert_eq!(high(&"A".repeat(39), width), 12.0 + 40.0 + 12.0);
    assert_eq!(high("---", width), 12.0 + 1.0 + 12.0);
    // No room yet: every letter a line, and nothing that is no number.
    assert_eq!(high("aaa", 0.0), 12.0 + 60.0 + 12.0);
}
