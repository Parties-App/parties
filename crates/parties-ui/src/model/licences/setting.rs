//! How the text of a licence is set: a function of the text alone.
//!
//! Such a text comes in lines of eighty columns, of which a phone holds
//! fifty letters: the lines are joined to paragraphs, which wrap where they
//! have to. What is a title, a list or a table is guessed from the spaces
//! and from what a line begins with. A guess that is wrong breaks a line
//! where none was, or joins two. No letter and no sign is lost, added or
//! moved, but for the lines drawn with signs, which are drawn as lines.
//!
//! Half a megabyte takes about ten milliseconds, so it is done where the file
//! is read and never in the thread of the window.

/// How far a tab goes at most.
const TAB: usize = 8;
/// The least of the signs that make a line of nothing else a drawn one.
const DRAWN: usize = 3;
/// Lines that all begin with so many spaces were in the middle of the page.
const IN_THE_MIDDLE: usize = 16;
/// So many spaces between two words are a column of a table.
const COLUMN: &str = "   ";
/// The most characters in brackets that are the number of a point.
const NUMBER: usize = 4;
/// The most characters of one paragraph: it is one row of the list, and a
/// row is built whole.
const LONGEST: usize = 4000;
/// What a line of a title counts as at least: about what a phone has on one.
const LINE: usize = 50;

/// A text as it is set, from its beginning to its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LicenceText {
    pub blocks: Vec<LicenceBlock>,
}

/// Something of a text, over the width of its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LicenceBlock {
    /// Lines in the middle, right under each other.
    Title(Vec<SetWords>),
    /// A line that was drawn with signs.
    Rule,
    Paragraph {
        inset: Inset,
        words: SetWords,
    },
}

/// Words that are laid out together, and what is to be known of them to guess
/// how much room they will need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetWords {
    pub words: String,
    /// How many characters they have.
    pub count: usize,
    /// Most of their letters are capitals, which are wider.
    pub in_capitals: bool,
}

impl From<String> for SetWords {
    fn from(words: String) -> Self {
        let (mut count, mut capitals, mut letters) = (0, 0, 0);
        for sign in words.chars() {
            count += 1;
            letters += usize::from(sign.is_alphabetic());
            capitals += usize::from(sign.is_uppercase());
        }
        Self {
            words,
            count,
            in_capitals: 2 * capitals > letters,
        }
    }
}

/// How far a paragraph is moved in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inset {
    None,
    Little,
    Much,
}

impl Inset {
    const fn of(columns: usize) -> Self {
        match columns {
            0 => Self::None,
            1..=4 => Self::Little,
            _ => Self::Much,
        }
    }
}

impl LicenceText {
    /// Sets `text`.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let lines = lines(text);
        let groups: Vec<Group<'_>> = groups(&lines);
        let least = groups.iter().filter_map(Group::indent).min().unwrap_or(0);
        let mut blocks = Vec::new();
        for group in groups {
            match group {
                Group::Rule => blocks.push(LicenceBlock::Rule),
                Group::Title(lines) => titles(&lines, &mut blocks),
                Group::Prose(lines) => paragraphs(&lines, least, &mut blocks),
            }
        }
        Self { blocks }
    }

    /// Whether it says anything: an empty one does not, nor do drawn lines.
    #[must_use]
    pub fn has_words(&self) -> bool {
        self.blocks.iter().any(|block| *block != LicenceBlock::Rule)
    }
}

/// A line without the spaces at its two ends.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    /// How many stood before it.
    indent: usize,
    words: String,
}

/// Lines that belong together.
enum Group<'a> {
    Rule,
    Title(Vec<&'a Line>),
    Prose(Vec<&'a Line>),
}

impl Group<'_> {
    /// The least indent of its lines, where that says something of the text.
    fn indent(&self) -> Option<usize> {
        match self {
            Self::Prose(lines) => lines.iter().map(|line| line.indent).min(),
            Self::Rule | Self::Title(_) => None,
        }
    }
}

/// The lines of `text`, with spaces for its tabs.
fn lines(text: &str) -> Vec<Line> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{c}', "\n\n")
        .split('\n')
        .map(|line| {
            let mut spaced = String::with_capacity(line.len());
            let mut column = 0;
            for letter in line.chars() {
                let width = if letter == '\t' {
                    TAB - column % TAB
                } else {
                    1
                };
                column += width;
                if letter.is_whitespace() {
                    spaced.extend(std::iter::repeat_n(' ', width));
                } else {
                    spaced.push(letter);
                }
            }
            let words = spaced.trim_start_matches(' ');
            Line {
                indent: spaced.len() - words.len(),
                words: words.trim_end_matches(' ').to_owned(),
            }
        })
        .collect()
}

/// `lines` in the groups that empty and drawn lines make of them.
fn groups(lines: &[Line]) -> Vec<Group<'_>> {
    let mut groups = Vec::new();
    let mut block: Vec<&Line> = Vec::new();
    for line in lines {
        let is_drawn = is_drawn(&line.words);
        if !is_drawn && !line.words.is_empty() {
            block.push(line);
            continue;
        }
        groups.extend(group(std::mem::take(&mut block)));
        if is_drawn {
            groups.push(Group::Rule);
        }
    }
    groups.extend(group(block));
    groups
}

fn group(block: Vec<&Line>) -> Option<Group<'_>> {
    if block.is_empty() {
        return None;
    }
    let is_title = block.iter().all(|line| line.indent >= IN_THE_MIDDLE);
    Some(if is_title {
        Group::Title(block)
    } else {
        Group::Prose(block)
    })
}

/// Whether a line is one that somebody drew.
fn is_drawn(line: &str) -> bool {
    let signs = || line.chars().filter(|sign| *sign != ' ');
    signs().all(|sign| "-=*_#~+/".contains(sign)) && signs().count() >= DRAWN
}

/// Titles of `lines`, each short enough for one row.
fn titles(lines: &[&Line], blocks: &mut Vec<LicenceBlock>) {
    let (mut title, mut length) = (Vec::new(), 0);
    for words in lines.iter().flat_map(|line| cut(&one_space(&line.words))) {
        let more = words.chars().count().max(LINE);
        if length + more > LONGEST && !title.is_empty() {
            blocks.push(LicenceBlock::Title(std::mem::take(&mut title)));
            length = 0;
        }
        length += more;
        title.push(SetWords::from(words));
    }
    blocks.push(LicenceBlock::Title(title));
}

/// The paragraphs of `lines`, in a text whose lines are all moved in by
/// `least`.
fn paragraphs(lines: &[&Line], least: usize, blocks: &mut Vec<LicenceBlock>) {
    let longest = lines.iter().map(|line| length(line)).max().unwrap_or(0);
    let begins = |index: usize| {
        let Some(before) = index.checked_sub(1).map(|index| lines[index]) else {
            return true;
        };
        let line = lines[index];
        begins_with_a_mark(&line.words)
            || 3 * length(before) < 2 * longest
            || [line, before]
                .iter()
                .any(|line| line.words.contains(COLUMN))
    };
    let mut from = 0;
    for end in 1..=lines.len() {
        if end < lines.len() && !begins(end) {
            continue;
        }
        let of = &lines[from..end];
        let indent = of.iter().map(|line| line.indent).min().unwrap_or(least);
        let inset = Inset::of(indent - least);
        let pieces = cut(&joined(of)).into_iter();
        blocks.extend(pieces.map(|words| LicenceBlock::Paragraph {
            inset,
            words: words.into(),
        }));
        from = end;
    }
}

fn length(line: &Line) -> usize {
    line.words.chars().count()
}

/// `lines` as one, with a space between two of them, but for a word that was
/// divided at its hyphen.
fn joined(lines: &[&Line]) -> String {
    let mut words = String::new();
    for line in lines {
        let mut end = words.chars().rev();
        let is_divided = end.next() == Some('-') && end.next().is_some_and(char::is_alphabetic);
        if !words.is_empty() && !is_divided {
            words.push(' ');
        }
        words.push_str(&one_space(&line.words));
    }
    words
}

/// `words` with one space where there are several.
fn one_space(words: &str) -> String {
    let words: Vec<_> = words.split(' ').filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// Whether `line` begins with something that makes it one of its own: who has
/// the rights, or the sign or the number of a point.
fn begins_with_a_mark(line: &str) -> bool {
    let of_rights = ["Copyright", "\u{a9}", "All rights reserved"];
    if of_rights.iter().any(|mark| line.starts_with(mark)) {
        return true;
    }
    let Some((mark, _)) = line.split_once(' ') else {
        return false;
    };
    if let Some(number) = mark
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return (1..=NUMBER).contains(&number.chars().count());
    }
    matches!(mark, "-" | "*" | "\u{2022}") || mark.strip_suffix(['.', ')']).is_some_and(is_point)
}

/// Whether `number` is one letter, or a number with or without parts: "2.1".
fn is_point(number: &str) -> bool {
    let mut signs = number.chars();
    match (signs.next(), signs.next()) {
        (Some(one), None) => one.is_alphanumeric(),
        (Some(first), Some(_)) => {
            first.is_ascii_digit()
                && number
                    .chars()
                    .all(|sign| sign.is_ascii_digit() || sign == '.')
        }
        (None, _) => false,
    }
}

/// `words` in pieces of at most [`LONGEST`] characters, cut at a space where
/// there is one.
fn cut(words: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = words;
    while let Some((end, _)) = rest.char_indices().nth(LONGEST) {
        // One that ends right before a space is whole.
        let space = if rest[end..].starts_with(' ') {
            Some(end)
        } else {
            rest[..end].rfind(' ').filter(|space| *space > 0)
        };
        let (piece, after) = rest.split_at(space.unwrap_or(end));
        pieces.push(piece.to_owned());
        rest = after.trim_start_matches(' ');
    }
    if !rest.is_empty() {
        pieces.push(rest.to_owned());
    }
    pieces
}

#[cfg(test)]
#[path = "setting_tests.rs"]
mod tests;
