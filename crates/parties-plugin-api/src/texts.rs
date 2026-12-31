//! The texts of a plugin: Fluent files, one for a language.

use core::iter;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use fluent_syntax::ast::{self, Pattern, PatternElement};
use fluent_syntax::parser;
use parties_proto::text::{self, TextError};

use crate::limits::{MAX_MESSAGE_BRACKETS, MAX_MESSAGE_LEN, MAX_NAMED_TEXT_CHARS};
use crate::line::{self, LineError};
use crate::message::{key_of, unknown_in};

/// Why a file of texts is refused. A line counts from 1.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TextsError {
    /// It is not UTF-8.
    #[error("it is not UTF-8")]
    NotText,
    /// It is no Fluent.
    #[error("the message at line {line} is no Fluent: {error}")]
    Syntax {
        /// Where the message starts.
        line: usize,
        /// What the parser says.
        error: String,
    },
    /// A message is longer than allowed.
    #[error("the message at line {line} has more than {MAX_MESSAGE_LEN} bytes")]
    TooLong {
        /// Where the message starts.
        line: usize,
    },
    /// A message has more brackets than allowed.
    #[error("the message at line {line} has more than {MAX_MESSAGE_BRACKETS} opening brackets")]
    TooManyBrackets {
        /// Where the message starts.
        line: usize,
    },
    /// A message uses what texts of plugins do not have.
    #[error("the message {key} at line {line} uses {what}, which the texts of a plugin cannot")]
    Unknown {
        /// Where the message starts.
        line: usize,
        /// Its key, with the `-` of a term.
        key: String,
        /// What it uses.
        what: &'static str,
    },
    /// English lacks a text that the manifest names.
    #[error("the message {0} is missing, which the manifest names")]
    Missing(String),
    /// A text that the manifest names is made of more than text.
    #[error("the message {0}, which the manifest names, has to be plain text, without {{ }}")]
    NotPlain(String),
    /// A text that the manifest names is not one line of plain characters,
    /// or, for the name of the plugin, breaks the rule for names.
    #[error("the message {key}, which the manifest names, is not allowed: {error}")]
    Named {
        /// The key of the message.
        key: String,
        /// What is wrong with it.
        error: LineError,
    },
    /// A text that the manifest names is too long.
    #[error(
        "the message {0}, which the manifest names, has more than {MAX_NAMED_TEXT_CHARS} characters"
    )]
    NamedTooLong(String),
}

/// The messages a manifest names.
#[derive(Default)]
pub(crate) struct Named<'a> {
    /// The key of the name of the plugin.
    name: &'a str,
    keys: Vec<&'a str>,
    /// Where each stands in `keys`. A manifest can name a thousand and a file
    /// have sixty thousand messages.
    places: HashMap<&'a str, usize>,
}

impl<'a> Named<'a> {
    pub(crate) fn new(name: &'a str, all: impl IntoIterator<Item = &'a str>) -> Self {
        let mut named = Self {
            name,
            ..Self::default()
        };
        for key in all {
            if let Entry::Vacant(place) = named.places.entry(key) {
                place.insert(named.keys.len());
                named.keys.push(key);
            }
        }
        named
    }
}

/// Checks a file of texts, and in it the messages whose keys are `named` by
/// the manifest. They have to be there if `complete`, as in English; other
/// languages fall back to it.
pub(crate) fn check(data: &[u8], named: &Named<'_>, complete: bool) -> Result<(), TextsError> {
    let source = core::str::from_utf8(data).map_err(|_| TextsError::NotText)?;
    let mut found = vec![false; named.keys.len()];
    for (line, message) in messages(source) {
        if message.len() > MAX_MESSAGE_LEN {
            return Err(TextsError::TooLong { line });
        }
        // The parser calls itself for a bracket inside another, without a
        // limit of its own: enough of them end the program.
        if message.matches(['{', '(']).count() > MAX_MESSAGE_BRACKETS {
            return Err(TextsError::TooManyBrackets { line });
        }
        if escape_is_cut(message) {
            let error = "an escape \\u without all of its digits".to_owned();
            return Err(TextsError::Syntax { line, error });
        }
        let parsed = parser::parse(message).map_err(|(_, errors)| TextsError::Syntax {
            line,
            error: errors.first().map(ToString::to_string).unwrap_or_default(),
        })?;
        for entry in &parsed.body {
            if let Some(what) = unknown_in(entry) {
                let key = key_of(message).to_owned();
                return Err(TextsError::Unknown { line, key, what });
            }
            let ast::Entry::Message(message) = entry else {
                continue;
            };
            let key = message.id.name;
            if let Some(place) = named.places.get(key) {
                check_named(key, message.value.as_ref(), key == named.name)?;
                found[*place] = true;
            }
        }
    }
    match named
        .keys
        .iter()
        .zip(found)
        .find(|(_, found)| complete && !found)
    {
        Some((key, _)) => Err(TextsError::Missing((*key).to_owned())),
        None => Ok(()),
    }
}

/// The messages of a file that was checked whose keys are `named` by the
/// manifest, as plain text.
pub(crate) fn named_in(data: &[u8], named: &Named<'_>) -> BTreeMap<String, String> {
    let source = String::from_utf8_lossy(data);
    let mut texts = BTreeMap::new();
    for (_, message) in messages(&source) {
        let Ok(parsed) = parser::parse(message) else {
            continue;
        };
        for entry in &parsed.body {
            if let ast::Entry::Message(message) = entry
                && named.places.contains_key(message.id.name)
                && let Some(text) = message.value.as_ref().and_then(plain)
            {
                let key = message.id.name.to_owned();
                texts.entry(key).or_insert(text);
            }
        }
    }
    texts
}

/// A message that is text and nothing else.
fn plain(value: &Pattern<&str>) -> Option<String> {
    let parts = value.elements.iter().map(|element| match element {
        PatternElement::TextElement { value } => Some(*value),
        PatternElement::Placeable { .. } => None,
    });
    parts.collect()
}

/// A text the manifest names is shown where nothing gives it arguments, and
/// its length has to be known: so it is text and nothing else. It stands
/// beside words of ours, also where a client says whose page this is, so it
/// may not break the line, turn its direction or draw nothing.
fn check_named(key: &str, value: Option<&Pattern<&str>>, is_name: bool) -> Result<(), TextsError> {
    let whole = value
        .and_then(plain)
        .ok_or_else(|| TextsError::NotPlain(key.to_owned()))?;
    let checked = if is_name {
        line::check(&whole, text::server_name)
    } else if whole.is_empty() {
        // The rule for topics allows this one. Fluent reads a lone CR as
        // content and then cuts it off.
        Err(TextError::Empty.into())
    } else {
        if whole.chars().count() > MAX_NAMED_TEXT_CHARS {
            return Err(TextsError::NamedTooLong(key.to_owned()));
        }
        line::check(&whole, text::topic)
    };
    checked.map_err(|error| TextsError::Named {
        key: key.to_owned(),
        error,
    })
}

/// Cuts a file before every line that starts a message, a term or a comment,
/// and gives each piece with the number of its first line.
///
/// Each is parsed by itself, so that a piece bounds how deep the parser goes.
/// It reads a whole file the same way: a message without a mistake ends where
/// the next one starts. The one thing that is refused though Fluent allows it
/// is a line inside of `{ }` that starts with a letter, `-` or `#` in its
/// first column.
pub(crate) fn messages(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = source;
    let mut line = 1;
    iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .match_indices('\n')
            .map(|(at, _)| at + 1)
            .find(|at| {
                rest[*at..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '-' || c == '#')
            })
            .unwrap_or(rest.len());
        let (message, behind) = rest.split_at(end);
        let start = line;
        line += message.matches('\n').count();
        rest = behind;
        Some((start, message))
    })
}

/// Whether a letter that is not ASCII stands where a digit of `\uXXXX` or
/// `\UXXXXXX` has to. `fluent-syntax` 0.12.0 cuts such a letter in two for its
/// message about the mistake, which panics.
fn escape_is_cut(message: &str) -> bool {
    message.match_indices('\\').any(|(at, _)| {
        let mut behind = message[at + 1..].chars();
        let digits = match behind.next() {
            Some('u') => 4,
            Some('U') => 6,
            _ => return false,
        };
        behind
            .take(digits)
            .find(|character| !character.is_ascii_hexdigit())
            .is_some_and(|character| !character.is_ascii())
    })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// Lines, and pieces of them, that could belong to the message before.
    const PIECES: &[&str] = &[
        "a = b\n",
        "c = d\r\n",
        "e =\n    f\n",
        "g = { $x ->\n   *[o] p\n}\n",
        "-t = b\n",
        "# c\n",
        " .c = d\n",
        "\n",
        "    b\n",
        "a = b",
        "a =",
        "# c",
        "\r\n",
        "\r",
        " ",
        "    ",
        "\t",
        "b",
        "{",
        "}",
        "{ $x ->",
        "*[o] p",
        "[q] r",
        "\u{2028}",
        "\u{feff}",
        "\"",
        "{ \"",
        "(",
        ")",
        ".",
        "é",
    ];

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        /// Who shows a text parses the whole file and not its pieces: what is
        /// let through has to be the same messages there.
        #[test]
        fn a_whole_file_says_what_its_pieces_say(pieces in vec(select(PIECES), 0..12)) {
            let source = pieces.concat();
            if check(source.as_bytes(), &Named::default(), false).is_ok() {
                let whole = parser::parse(source.as_str()).expect("a whole file");
                let pieces = messages(&source)
                    .flat_map(|(_, piece)| parser::parse(piece).expect("a piece").body);
                let is_text = |entry: &ast::Entry<&str>| {
                    matches!(entry, ast::Entry::Message(_) | ast::Entry::Term(_))
                };
                // Comments aside, which are joined or go to a message.
                let bare = |entry| match entry {
                    ast::Entry::Message(message) => {
                        ast::Entry::Message(ast::Message { comment: None, ..message })
                    }
                    ast::Entry::Term(term) => ast::Entry::Term(ast::Term { comment: None, ..term }),
                    other => other,
                };
                let whole: Vec<_> = whole.body.into_iter().filter(is_text).map(bare).collect();
                let pieces: Vec<_> = pieces.filter(is_text).map(bare).collect();
                prop_assert_eq!(whole, pieces);
            }
        }
    }

    #[test]
    fn a_file_is_cut_before_its_messages() {
        let source = "\n# About\none = 1\n    more\n\n-two = 2\n .attribute = 3\nthree = { $a ->\n   *[x] 4\n}\n";
        let cut: Vec<_> = messages(source).collect();
        assert_eq!(
            cut,
            [
                (1, "\n"),
                (2, "# About\n"),
                (3, "one = 1\n    more\n\n"),
                (6, "-two = 2\n .attribute = 3\n"),
                (8, "three = { $a ->\n   *[x] 4\n}\n"),
            ]
        );
        assert_eq!(check(source.as_bytes(), &Named::default(), true), Ok(()));
    }

    #[test]
    fn a_mistake_is_found_at_its_line() {
        let error = check(b"one = 1\n\ntwo\n", &Named::default(), true).expect_err("no value");
        assert!(
            matches!(error, TextsError::Syntax { line: 3, .. }),
            "{error}"
        );
    }

    #[test]
    fn brackets_in_brackets_end_nothing() {
        // A function is refused, but not before it was read.
        let function = |key: &str| TextsError::Unknown {
            line: 1,
            key: key.to_owned(),
            what: "a function",
        };
        for (open, close, most) in [("{", "}", Ok(())), ("A(", ")", Err(function("deep")))] {
            let nested = |depth: usize| {
                format!(
                    "deep = {{ {} 1 {} }}",
                    open.repeat(depth),
                    close.repeat(depth)
                )
            };
            assert_eq!(
                check(
                    nested(MAX_MESSAGE_BRACKETS - 1).as_bytes(),
                    &Named::default(),
                    true
                ),
                most
            );
            assert_eq!(
                check(
                    nested(MAX_MESSAGE_BRACKETS).as_bytes(),
                    &Named::default(),
                    true
                ),
                Err(TextsError::TooManyBrackets { line: 1 })
            );
        }
    }

    #[test]
    fn a_letter_in_an_escape_is_a_mistake() {
        for escape in ["\\u12é4", "\\Ué", "\\u12", "\\q", "\\"] {
            let source = format!("one = {{ \"{escape}\" }}");
            let error = check(source.as_bytes(), &Named::default(), true).expect_err(escape);
            assert!(
                matches!(error, TextsError::Syntax { line: 1, .. }),
                "{error}"
            );
        }
        assert_eq!(
            check(
                "one = { \"\\u00e9é\" } C:\\users".as_bytes(),
                &Named::default(),
                true
            ),
            Ok(())
        );
    }
    /// Every message is looked up and not compared with every key: a manifest
    /// names a thousand, and a file has sixty thousand messages.
    #[test]
    fn many_keys_do_not_make_many_messages_slow() {
        let source = "k=a\n".repeat(20_000);
        let keys: Vec<String> = (0..2000).map(|index| format!("key-{index}")).collect();
        let time = |named: &Named<'_>| {
            let run = || {
                let start = Instant::now();
                assert_eq!(check(source.as_bytes(), named, false), Ok(()));
                start.elapsed()
            };
            (0..5).map(|_| run()).min().expect("a run")
        };
        let few = time(&Named::new("", ["key-0"]));
        let many = time(&Named::new("", keys.iter().map(String::as_str)));
        // Compared one by one it takes thirty times as long and more.
        assert!(many < few * 5, "{many:?} for many keys, {few:?} for one");
    }
}
