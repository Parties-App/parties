//! The texts of a page that are messages of its plugin, in the language of
//! the user.
//!
//! How long a message gets, and what is in it, is checked by nobody before
//! here (`docs/architecture/21-plugins.md` section 5.2). So each is made
//! readable first, then cut to [`MAX_PAGE_TEXT_CHARS`], and all of a page
//! together to [`MAX_PAGE_TEXT_LEN`], in the order of the page and never inside
//! a character people see as one. A text that was made is kept with the page
//! and not made again for the next one that has it.
//!
//! A text that is no message was checked with the page and is not here.

use core::fmt::{self, Write};
use std::{borrow::Cow, sync::Arc};

use parties_plugin_api::{
    Spent,
    limits::{MAX_PAGE_TEXT_CHARS, MAX_PAGE_TEXT_LEN, MAX_TEXT_CHARS, MAX_TEXT_SOURCE_LEN},
    page::{Element, Text},
};
use parties_proto::{
    plugins::{Lines, readable},
    v2::plugin_text::Kind,
};
use unicode_segmentation::UnicodeSegmentation;

use super::shown::Shown;

/// The most bytes of the plugin's files of texts that are read for one page.
/// Each text may read [`MAX_TEXT_SOURCE_LEN`], and a page has thousands: those
/// for which nothing is left stay empty until the next page has them made.
const MAX_PAGE_TEXT_SOURCE_LEN: usize = 64 * MAX_TEXT_SOURCE_LEN;

/// Makes texts of the messages of a page: it knows the plugin, the language of
/// the user, how the members are called and what time it is where the user is.
pub trait PageTexts: Send + Sync {
    /// Writes `text` to `to`, and says what that took. The text ends where `to`
    /// takes no more. `None` for a message the plugin does not have.
    fn tell(&self, text: &Text, to: &mut dyn Write) -> Option<Spent>;
}

/// What the messages of a node became.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Word {
    /// `None` where the page has the text itself, or there is none.
    pub text: Option<Made>,
    pub name: Option<Made>,
}

/// A text that was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Made {
    text: Arc<str>,
    /// The other texts of the page left all the room it needs.
    is_whole: bool,
}

impl core::ops::Deref for Made {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

/// By the places of the nodes in the page.
#[derive(Debug, Default)]
pub(super) struct Words(Vec<Word>);

impl Words {
    pub fn of(&self, index: u32) -> &Word {
        static NONE: Word = Word {
            text: None,
            name: None,
        };
        self.0.get(index as usize).unwrap_or(&NONE)
    }
}

/// What the page has under a text that is no message.
pub(super) fn plain(text: &Text) -> &str {
    match &text.kind {
        Some(Kind::Plain(plain)) => plain,
        Some(Kind::Message(_)) | None => "",
    }
}

/// The words of the page of `shown`. Those of `before` are taken over where the
/// same node has the same message.
pub(super) fn made(shown: &Shown, before: &Shown, texts: &dyn PageTexts) -> Words {
    let mut left = Left {
        bytes: MAX_PAGE_TEXT_LEN,
        source: MAX_PAGE_TEXT_SOURCE_LEN,
    };
    let nodes = shown.page.nodes().iter().map(|node| {
        let had = before.node(&node.key);
        let had = had.map(|(index, node)| (node, before.words.of(index)));
        let lines = match node.element {
            Element::Text(_) => Lines::Many,
            _ => Lines::One,
        };
        let text = node.element.text().filter(is_message).map(|text| {
            let same = had.filter(|(had, _)| had.element.text() == Some(text));
            let made = same.and_then(|(_, word)| word.text.as_ref());
            left.give(text, lines, made, texts)
        });
        let name = node.name.as_ref().filter(is_message).map(|name| {
            let same = had.filter(|(had, _)| had.name.as_ref() == Some(name));
            let made = same.and_then(|(_, word)| word.name.as_ref());
            left.give(name, Lines::One, made, texts)
        });
        Word { text, name }
    });
    Words(nodes.collect())
}

fn is_message(text: &&Text) -> bool {
    matches!(text.kind, Some(Kind::Message(_)))
}

/// What is left for the texts of a page.
struct Left {
    bytes: usize,
    source: usize,
}

impl Left {
    fn give(
        &mut self,
        text: &Text,
        lines: Lines,
        had: Option<&Made>,
        texts: &dyn PageTexts,
    ) -> Made {
        let made = match had {
            Some(had) if had.is_whole => had.clone(),
            _ if self.bytes == 0 || self.source == 0 => Made {
                text: Arc::default(),
                is_whole: false,
            },
            _ => self.make(text, lines, texts),
        };
        let fits = beginning(&made.text, usize::MAX, self.bytes);
        self.bytes -= fits.len();
        if fits.len() == made.text.len() {
            return made;
        }
        Made {
            text: fits.into(),
            is_whole: false,
        }
    }

    fn make(&mut self, text: &Text, lines: Lines, texts: &dyn PageTexts) -> Made {
        let mut told = Told::default();
        match texts.tell(text, &mut told) {
            Some(spent) => self.source = self.source.saturating_sub(spent.source),
            None => told.text = missing(text),
        }
        let read: Cow<'_, str> = readable(&told.text, lines);
        Made {
            text: beginning(&read, MAX_PAGE_TEXT_CHARS, usize::MAX).into(),
            is_whole: true,
        }
    }
}

/// What stands for a message the plugin has in no language, as Fluent writes
/// one that is missing in another.
fn missing(text: &Text) -> String {
    match &text.kind {
        Some(Kind::Message(message)) => format!("{{{}}}", message.id),
        Some(Kind::Plain(_)) | None => String::new(),
    }
}

/// The beginning of `text` with at most so many characters and bytes, which
/// ends where a character ends that people see as one. One of those can be
/// longer than all there may be, and is left out as well.
pub(super) fn beginning(text: &str, mut characters: usize, bytes: usize) -> &str {
    if text.len() <= bytes.min(characters) {
        return text;
    }
    let mut end = 0;
    for (at, seen) in text.grapheme_indices(true) {
        let many = seen.chars().count();
        if many > characters || at + seen.len() > bytes {
            break;
        }
        characters -= many;
        end = at + seen.len();
    }
    &text[..end]
}

/// A text that is [`readable`] without the breaks that would make more than so
/// many lines of it, of which there is at least one. The toolkit begins a line at
/// each break in a text that does not wrap or has all the room it wants, whatever
/// it was told about lines.
pub(super) fn first_lines(text: &str, lines: usize) -> Cow<'_, str> {
    match text.match_indices('\n').nth(lines.saturating_sub(1)) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]).into(),
        None => text.into(),
    }
}

/// At most `most` of the characters people see as one, the last of them an
/// ellipsis if `text` has more.
pub(super) fn short(text: &str, most: usize) -> Cow<'_, str> {
    let Some((end, _)) = text.grapheme_indices(true).nth(most) else {
        return text.into();
    };
    let (last, _) = text[..end]
        .grapheme_indices(true)
        .next_back()
        .unwrap_or((0, ""));
    format!("{}\u{2026}", &text[..last]).into()
}

/// Takes in as much of a text as one can have ([`MAX_TEXT_CHARS`]).
struct Told {
    text: String,
    left: usize,
}

impl Default for Told {
    fn default() -> Self {
        Self {
            text: String::new(),
            left: MAX_TEXT_CHARS,
        }
    }
}

impl Write for Told {
    fn write_str(&mut self, more: &str) -> fmt::Result {
        for character in more.chars() {
            self.left = self.left.checked_sub(1).ok_or(fmt::Error)?;
            self.text.push(character);
        }
        Ok(())
    }
}
