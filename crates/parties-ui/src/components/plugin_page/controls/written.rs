//! What a person writes into a field of a page, before it is in there: made
//! readable, cut to what the field takes, and looked at for a recovery phrase.

use std::{borrow::Cow, ops::Range};

use parties_identity::PhraseV2;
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
/// words. What is read for that is wiped by who reads it.
pub(in super::super) fn has_phrase(text: &str) -> bool {
    let text = beginning(text, usize::MAX, MAX_LOOKED_THROUGH);
    let place = |word: &str| word.as_ptr() as usize - text.as_ptr() as usize;
    let words: Vec<Range<usize>> = text
        .split_whitespace()
        .map(|word| place(word)..place(word) + word.len())
        .collect();
    PHRASES.into_iter().any(|count| {
        words.windows(count).any(|words| {
            let all = words[0].start..words[count - 1].end;
            PhraseV2::parse(&text[all]).is_ok()
        })
    })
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
