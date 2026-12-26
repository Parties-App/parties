//! A file with the licences of what others made, as a host might bring it
//! along: entries of every kind there can be, with texts of files that are
//! in the tree.

use std::sync::Arc;

use crate::model::{LicenceBook, LicencePart, LicenceText, Licences, ShellState};

const OWN: &str = include_str!("../../../../../LICENSE");
const APACHE: &str = include_str!("../../../../parties-audio/model/deepfilternet3/LICENSE-APACHE");
const FONT: &str = include_str!("../../../fonts/Inter-OFL.txt");

/// The place in [`book`] of the entry with a very long name and five texts.
pub const LONGEST: usize = 1;
/// The place in [`book`] of the one of which only its name and licence are
/// known.
pub const BAREST: usize = 2;
/// The place in [`book`] of the one whose text is missing.
pub const WITHOUT_TEXT: usize = 3;

/// `state` in a client whose host brings such a file along: nobody has asked
/// for it yet.
pub fn brought(mut state: ShellState) -> ShellState {
    state.app.licences = Some(Licences::Unread);
    state
}

/// The file is read at once, where the host brings one, unless it was.
pub(in crate::fixtures) fn read(state: &mut ShellState) {
    let licences = state.app.licences.as_mut();
    if let Some(licences) = licences.filter(|licences| licences.book().is_none()) {
        *licences = Licences::Read(Arc::new(book()));
    }
}

fn set(text: &str) -> Arc<LicenceText> {
    Arc::new(LicenceText::of(text))
}

/// A file with an entry of each kind.
pub fn book() -> LicenceBook {
    LicenceBook {
        own: set(OWN),
        parts: vec![
            LicencePart {
                authors: vec!["The authors of the font".to_owned()],
                part_of: Some("parties-ui 2.0.0".to_owned()),
                source: Some("https://rsms.me/inter/".to_owned()),
                ..part("Inter", "4.1", "OFL-1.1", &[FONT])
            },
            LicencePart {
                authors: (1..=12)
                    .map(|number| format!("Author {number} <author-{number}@example.org>"))
                    .collect(),
                part_of: Some("a-library-that-brings-another-along 12.0.3".to_owned()),
                source: Some(
                    "https://example.org/a/very/long/address/without/any/space/in/it/that/ends/somewhere"
                        .to_owned(),
                ),
                ..part(
                    "a-library-with-a-name-that-nobody-would-want-to-type-twice",
                    "0.12.0-beta.7+build.20261226",
                    "(MIT OR Apache-2.0) AND BSD-3-Clause AND ISC AND Zlib AND OFL-1.1",
                    &[APACHE, OWN, FONT, OWN, APACHE],
                )
            },
            LicencePart {
                version: None,
                ..part("A table of numbers", "", "Public domain", &[OWN])
            },
            part("nothing-with-it", "1.0.0", "MIT", &[]),
        ],
    }
}

/// A file with `count` entries of one text each.
pub fn many(count: usize) -> LicenceBook {
    let own = set(OWN);
    let part = |number| LicencePart {
        texts: vec![Arc::clone(&own)],
        ..part(
            &format!("library-{number}"),
            &format!("0.{number}.0"),
            "MIT OR Apache-2.0",
            &[],
        )
    };
    LicenceBook {
        own: Arc::clone(&own),
        parts: (0..count).map(part).collect(),
    }
}

/// An entry of which nothing else is known.
pub fn part(name: &str, version: &str, licence: &str, texts: &[&str]) -> LicencePart {
    LicencePart {
        name: name.to_owned(),
        version: Some(version.to_owned()),
        licence: licence.to_owned(),
        texts: texts.iter().map(|text| set(text)).collect(),
        ..LicencePart::default()
    }
}

/// An entry whose only text has at least `bytes` bytes, as one of a real file
/// has 472 000: many licences one after another.
pub fn endless(bytes: usize) -> LicencePart {
    let one = format!("{APACHE}\n----\n{OWN}\n----\n");
    part(
        "endless",
        "1.0.0",
        "MIT",
        &[&one.repeat(bytes / one.len() + 1)],
    )
}
