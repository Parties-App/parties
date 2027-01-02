//! The keys of the nodes. A node with the key it had on the last page is the
//! same thing: it keeps the focus and what is typed into it, and travels to a
//! new place.
//!
//! What was given a key has that one. Everything else gets one from its place:
//! the key of what it lies in, a letter for its kind and its number among those
//! of its kind there. So a text that comes before a button does not make
//! another button of it.

use std::collections::HashMap;

use crate::hash::fnv;
use crate::wit::client::parties::plugin::ui::Element;

/// The longest key that is kept as it was given.
const MAX_GIVEN: usize = 96;
/// The longest key others are made from as it is. All keys count against the
/// 256 KiB of names and texts of a page.
const MAX_PARENT: usize = 24;

/// The keys that are taken on a page, each with the last number that was put
/// behind it.
#[derive(Default)]
pub(super) struct Keys(HashMap<String, usize>);

/// How many of each kind have no key of their own in one place.
#[derive(Default)]
pub(super) struct Counts(HashMap<char, usize>);

impl Keys {
    /// The key of the root.
    pub(super) fn of_root(&mut self, given: Option<&str>) -> String {
        self.take(given.map_or_else(|| "page".to_owned(), fitting))
    }

    /// The key of something that lies in what has the key `parent`.
    pub(super) fn of_child(
        &mut self,
        given: Option<&str>,
        parent: &str,
        counts: &mut Counts,
        element: &Element,
    ) -> String {
        let key = match given {
            Some(given) => fitting(given),
            None => {
                let kind = letter(element);
                let count = counts.0.entry(kind).or_default();
                let number = *count;
                *count += 1;
                if parent.len() <= MAX_PARENT {
                    format!("{parent}.{kind}{number}")
                } else {
                    format!("{}.{kind}{number}", short(parent))
                }
            }
        };
        self.take(key)
    }

    /// The key, or the first like it that nothing else has.
    fn take(&mut self, key: String) -> String {
        let Some(last) = self.0.get(&key) else {
            self.0.insert(key.clone(), 1);
            return key;
        };
        let mut number = last + 1;
        let next = loop {
            let next = format!("{key}~{number}");
            if !self.0.contains_key(&next) {
                break next;
            }
            number += 1;
        };
        self.0.insert(key, number);
        self.0.insert(next.clone(), 1);
        next
    }
}

/// A key as a page may have it: a long one, and one with letters that could be
/// some that nobody sees, goes by its hash.
fn fitting(key: &str) -> String {
    let is_plain = |byte: u8| byte.is_ascii_graphic() || byte == b' ';
    if (1..=MAX_GIVEN).contains(&key.len()) && key.bytes().all(is_plain) {
        key.to_owned()
    } else {
        short(key)
    }
}

fn short(key: &str) -> String {
    format!("~{:016x}", fnv(key.as_bytes()))
}

fn letter(element: &Element) -> char {
    match element {
        Element::Row => 'r',
        Element::Column => 'c',
        Element::Stack => 's',
        Element::Scene(_) => 'n',
        Element::Scroll(_) => 'l',
        Element::Text(_) => 't',
        Element::Image(_) => 'i',
        Element::Icon(_) => 'y',
        Element::Avatar(_) => 'a',
        Element::Button(_) => 'b',
        Element::TextField(_) => 'f',
        Element::Slider(_) => 'd',
        Element::Toggle(_) => 'g',
        Element::Progress(_) => 'p',
        Element::Clock(_) => 'k',
        Element::Link(_) => 'u',
        Element::Divider => 'v',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_from_a_place_counts_its_kind_alone() {
        let mut keys = Keys::default();
        let mut counts = Counts::default();
        let mut next = |given, element| keys.of_child(given, "page", &mut counts, &element);
        assert_eq!(next(None, Element::Row), "page.r0");
        assert_eq!(next(None, Element::Divider), "page.v0");
        assert_eq!(next(Some("ace"), Element::Row), "ace");
        assert_eq!(next(None, Element::Row), "page.r1");
    }

    #[test]
    fn a_key_that_is_taken_gets_a_number() {
        let mut keys = Keys::default();
        let mut of = |given| {
            let counts = &mut Counts::default();
            keys.of_child(Some(given), "page", counts, &Element::Row)
        };
        assert_eq!(of("ace"), "ace");
        assert_eq!(of("ace"), "ace~2");
        assert_eq!(of("ace~2"), "ace~2~2");
        assert_eq!(of("ace"), "ace~3");
    }

    /// 32 in each other, under a parent with the longest key there is.
    #[test]
    fn no_key_is_too_long_or_has_a_letter_nobody_sees() {
        let mut keys = Keys::default();
        let mut given = vec![
            String::new(),
            "x".repeat(MAX_GIVEN),
            "x".repeat(4000),
            "a\u{200b}b".to_owned(),
            "line\n".to_owned(),
            "Олена".to_owned(),
        ];
        given.extend(given.clone());
        for given in given {
            let mut key = keys.of_root(Some(&given));
            for _ in 0..32 {
                assert!((1..=128).contains(&key.len()), "{key}");
                assert!(key.bytes().all(|byte| (0x20..0x7f).contains(&byte)));
                let mut counts = Counts::default();
                key = keys.of_child(None, &key, &mut counts, &Element::Row);
                assert!(key.len() <= 32, "{key} takes the room of the texts");
            }
        }
    }
}
