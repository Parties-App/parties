//! What a person writes into a field of a page, before it is in there: made
//! readable, cut to what the field takes, and looked at for a recovery phrase.

use std::{borrow::Cow, ops::Range};

use parties_identity::{PhraseV2, wordlist};
use parties_plugin_api::limits::MAX_FIELD_CHARS;
use parties_proto::plugins::{Lines, readable};

use super::super::words::beginning;

/// So many words a recovery phrase can have.
const PHRASES: [usize; 5] = [12, 15, 18, 21, 24];
/// The most bytes that are looked through for one, from the beginning: what a
/// field takes, and as much again for one that begins in there and ends outside.
const MAX_LOOKED_THROUGH: usize = MAX_FIELD_CHARS as usize * 4 * 2;

/// What becomes of a change of a field.
#[derive(Debug, PartialEq, Eq)]
pub(in super::super) enum Change {
    /// It is made as it is.
    Whole,
    /// This is put in, in place of what was to be.
    Part(String),
    /// Nothing changes.
    None,
    /// Nothing changes: it was a recovery phrase, and only a part of it had room.
    NoPhrase,
}

/// What becomes of `new`, which would take the place of `old` when something is
/// put into it in place of `chosen`, or taken out of it.
pub(in super::super) fn change(
    old: &str,
    chosen: Option<Range<usize>>,
    new: &str,
    most: u16,
) -> Change {
    let most = usize::from(most);
    let (had, has) = (old.chars().count(), new.chars().count());
    if has <= most && is_read(new) {
        return Change::Whole;
    }
    let Some((left, put)) = chosen.and_then(|chosen| put_in(old, chosen, new)) else {
        // Something was taken out beside the caret, or a change was taken back. That
        // can lead to a text the field does not take any more.
        return if has < had {
            Change::Whole
        } else {
            Change::None
        };
    };
    if put.is_empty() {
        return Change::Whole;
    }
    let put = readable(put, Lines::One);
    let part = beginning(&put, most.saturating_sub(left), usize::MAX);
    if part.len() < put.len() && (has_phrase(&put) || has_phrase(new)) {
        Change::NoPhrase
    } else if part.is_empty() {
        Change::None
    } else {
        Change::Part(part.to_owned())
    }
}

fn is_read(text: &str) -> bool {
    matches!(readable(text, Lines::One), Cow::Borrowed(_))
}

/// How many characters of `old` are left beside `chosen`, and what stands in its
/// place in `new`. `None` if that is not how the one became the other.
pub(in super::super) fn put_in<'a>(
    old: &str,
    chosen: Range<usize>,
    new: &'a str,
) -> Option<(usize, &'a str)> {
    let (ahead, behind) = (old.get(..chosen.start)?, old.get(chosen.end..)?);
    let put = new.strip_prefix(ahead)?.strip_suffix(behind)?;
    Some((ahead.chars().count() + behind.chars().count(), put))
}

/// Whether a recovery phrase of Parties is in there, by itself or among other
/// words, and whatever marks, numbers and line ends stand between its own. What
/// nobody sees can stand between them or within them.
pub(in super::super) fn has_phrase(text: &str) -> bool {
    let text = beginning(text, usize::MAX, MAX_LOOKED_THROUGH);
    let is_in = |text: &str| {
        let words = words(text);
        can_be_phrases(&words).any(|words| PhraseV2::parse(&words.join(" ")).is_ok())
    };
    is_in(text) || text.contains(is_unseen) && is_in(&text.replace(is_unseen, ""))
}

/// Signs for whoever lays out a text, which are not drawn: a place where a word may
/// be broken, a joiner, the way a text runs, a variant of the sign before.
fn is_unseen(character: char) -> bool {
    matches!(
        character,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// What the words of a phrase are to be found among. All of those are English, of
/// letters without any mark. So whatever else there is ends a word: a mark that
/// belongs to the letter before it, an apostrophe, a letter of another script that
/// stands beside it. Beside a word none of that can hide it; within one it does.
fn words(text: &str) -> Vec<&str> {
    let words = text.split(|letter: char| !letter.is_ascii_alphabetic());
    words.filter(|word| !word.is_empty()).collect()
}

/// As many words of the list in a row as a phrase has. In a text that is none there
/// is hardly ever one.
fn can_be_phrases<'a>(words: &'a [&'a str]) -> impl Iterator<Item = &'a [&'a str]> {
    let is_other = |word: &&str| wordlist::index_of(word).is_none();
    let rows = words.split(is_other);
    rows.flat_map(|row| PHRASES.into_iter().flat_map(|count| row.windows(count)))
}

/// As much of it as the client part hears: a page can take less than it did when
/// the person wrote it.
pub(super) fn heard(text: &str, most: u16) -> &str {
    beginning(text, most.into(), usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(old: &str, chosen: Range<usize>, put: &str, most: u16) -> Change {
        let new = format!("{}{put}{}", &old[..chosen.start], &old[chosen.end..]);
        change(old, Some(chosen), &new, most)
    }

    fn part(part: &str) -> Change {
        Change::Part(part.to_owned())
    }

    #[test]
    fn what_fits_goes_in_and_of_the_rest_the_beginning() {
        assert_eq!(put("ab", 2..2, "c", 3), Change::Whole);
        assert_eq!(put("abc", 3..3, "d", 3), Change::None);
        assert_eq!(put("ab", 1..1, "xyz", 4), part("xy"));
        // What is chosen makes room.
        assert_eq!(put("abcd", 1..3, "wxyz", 4), part("wx"));
        // Counted are characters and not bytes, as in the types of a page.
        assert_eq!(put("\u{e4}\u{f6}", 4..4, "\u{fc}", 3), Change::Whole);
        // None that people see as one is cut in two.
        let family = "\u{1f468}\u{200d}\u{1f469}";
        assert_eq!(put("", 0..0, &format!("a{family}"), 3), part("a"));
    }

    #[test]
    fn a_phrase_that_has_no_room_is_not_put_in_however_much_comes_with_it() {
        let phrase = format!("{}about", "abandon ".repeat(11));
        let long = format!("{}{phrase}{}", "so ".repeat(330), " so".repeat(9_000));
        for (most, comes) in [(1_024, &long), (20, &phrase)] {
            assert_eq!(put("", 0..0, comes, most), Change::NoPhrase);
        }
        // Without one the beginning of it is put in.
        let long = long.replace("about", "above");
        let Change::Part(part) = put("", 0..0, &long, 1_024) else {
            panic!("not a part");
        };
        assert_eq!(part.chars().count(), 1_024);
    }

    /// The published one of 24 words.
    fn longest() -> String {
        format!("{}art", "abandon ".repeat(23))
    }

    #[test]
    fn a_phrase_is_known_however_its_words_are_written_down() {
        let shortest = format!("{}about", "abandon ".repeat(11));
        for phrase in [shortest, longest()] {
            let words: Vec<&str> = phrase.split(' ').collect();
            let numbered = |between: &str| {
                let words = (1..).zip(&words);
                let words = words.map(|(number, word)| format!("{number}{between}{word}"));
                words.collect::<Vec<_>>().join(" ")
            };
            let forms = [
                phrase.clone(),
                phrase.to_uppercase(),
                format!("{phrase}."),
                format!("\"{phrase}\""),
                format!("\u{201c}{phrase}\u{201d}"),
                words.join(", "),
                words.join(","),
                words.join("-"),
                words.join("\r\n"),
                words.join("\u{200b}"),
                numbered(". "),
                numbered(""),
                format!("phrase:{phrase}"),
                format!("my phrase is {phrase}, and nobody's else"),
                format!("\u{43c}\u{43e}\u{44f}{phrase}\u{6211}"),
                words.join("\u{301} "),
                phrase.replace("an", "a\u{ad}n"),
                phrase.replace("do", "\u{200b}d\u{2060}o\u{fe0f}"),
                phrase.replace('b', "\u{feff}b"),
            ];
            for form in &forms {
                assert!(has_phrase(form), "{form}");
            }
            // Other words between its own hide it.
            assert!(!has_phrase(&words.join(" and ")));
        }
    }

    #[test]
    fn a_long_text_is_read_word_by_word_and_hardly_anything_twice() {
        let count = |text: &str| can_be_phrases(&words(text)).count();
        let prose = "We want to play the song about the moon, don't we? ".repeat(150);
        assert!(prose.len() > 7_000);
        assert_eq!(count(&prose), 0);
        // Nothing but words of the list: as often as there are lengths.
        let worst = "abandon ".repeat(1_000);
        assert!(count(&worst) < 5 * 1_000);
        assert!(!has_phrase(&worst));
    }

    #[test]
    fn it_is_one_line_that_can_be_read() {
        assert_eq!(put("a", 1..1, "b\nc\td", 9), part("b c d"));
        assert_eq!(put("a", 1..1, "\u{202e}", 9), Change::None);
        assert_eq!(put("a", 1..1, "\u{202e}b", 9), part("b"));
    }

    #[test]
    fn something_can_always_be_taken_out() {
        // The page takes less than it did.
        assert_eq!(change("abcdef", Some(6..6), "abcde", 3), Change::Whole);
        assert_eq!(change("abcdef", Some(1..3), "adef", 3), Change::Whole);
        assert_eq!(change("abcdef", None, "af", 1), Change::Whole);
        assert_eq!(heard("abcde", 3), "abc");
        assert_eq!(change("ab", None, "abcdef", 3), Change::None);
    }
}
