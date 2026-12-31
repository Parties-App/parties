//! What is left of a text of a plugin when somebody reads it.

use std::borrow::Cow;

/// Stands in front of a text to say how it is encoded.
const BYTE_ORDER_MARK: char = '\u{FEFF}';

/// Whether a text has several lines where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// As many as it says.
    Many,
    /// One: what breaks a line becomes a space.
    One,
}

/// What somebody reads of a text a plugin shows. A plugin shows texts it did
/// not write, such as the title of a track, so nothing in one is a fault; what
/// would break its place on the page is taken out instead:
///
/// - a line break is U+000A, or a space where there is one line: U+000D with
///   U+000A behind it, either of them alone, U+2028 and U+2029;
/// - a tab (U+0009) is a space;
/// - every other control character (U+0000 to U+001F, U+007F to U+009F), and
///   what embeds, overrides or isolates a direction (U+202A to U+202E, U+2066
///   to U+2069) is left out;
/// - so is U+FEFF in front.
///
/// Everything else stays, seen or not: scripts, emoji and flags are written
/// with marks, joiners and tags. A text never becomes longer by it, and one
/// that went through this stays as it is.
///
/// It is for the texts of a page (section 5.2 of
/// `docs/architecture/21-plugins.md`), once by themselves and once when a
/// message was made of them. What names something is held to
/// [`FORBIDDEN_IN_NAMES`](crate::text::FORBIDDEN_IN_NAMES).
#[must_use]
pub fn readable(text: &str, lines: Lines) -> Cow<'_, str> {
    let stays = |character| match character {
        '\n' => lines == Lines::Many,
        other => !breaks_line(other) && other != '\t' && !is_left_out(other),
    };
    if !text.starts_with(BYTE_ORDER_MARK) && text.chars().all(stays) {
        return Cow::Borrowed(text);
    }
    let line_break = match lines {
        Lines::Many => '\n',
        Lines::One => ' ',
    };
    let mut read = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            // The one behind it breaks the line.
            '\r' if characters.peek() == Some(&'\n') => {}
            _ if breaks_line(character) => read.push(line_break),
            '\t' => read.push(' '),
            BYTE_ORDER_MARK if read.is_empty() => {}
            _ if is_left_out(character) => {}
            _ => read.push(character),
        }
    }
    Cow::Owned(read)
}

fn breaks_line(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Those that are neither a line break nor a tab.
fn is_left_out(character: char) -> bool {
    character.is_control() || matches!(character, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}
