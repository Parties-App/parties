//! The texts of a plugin as they are shown: a message is looked up and put
//! together with its arguments (docs/architecture/21-plugins.md, sections 3
//! and 7).
//!
//! What a language file may use is a part of Fluent, and this is all that
//! evaluates it. The formatter our own texts go through is not for those of a
//! stranger: it panics on some of them, and what it does for one line has no
//! bound. Here each text has a budget ([`MAX_TEXT_STEPS`], [`MAX_TEXT_DEPTH`],
//! [`MAX_TEXT_CHARS`], [`MAX_TEXT_SOURCE_LEN`]), and ends where that does.

use core::fmt::{self, Write};
use std::borrow::Cow;
use std::collections::BTreeMap;

use fluent_syntax::ast::{
    Entry, Expression, InlineExpression, Pattern, PatternElement, VariantKey,
};
use fluent_syntax::{parser, unicode};
use intl_pluralrules::operands::PluralOperands;
use intl_pluralrules::{PluralCategory, PluralRuleType, PluralRules};
use unic_langid::LanguageIdentifier;

use crate::limits::{MAX_TEXT_CHARS, MAX_TEXT_DEPTH, MAX_TEXT_SOURCE_LEN, MAX_TEXT_STEPS};
use crate::texts::messages;

/// The language every plugin has.
const ENGLISH: &str = "en";

/// The digits behind the point that a plural rule looks at. More of them make
/// no other category in any language, and these fit the number they are kept in.
const FRACTION_DIGITS: usize = 15;

/// What an argument of a text is.
#[derive(Clone, Debug, PartialEq)]
pub enum TextValue<'a> {
    /// A text, which is shown as it is. In a selection it takes the choice that
    /// is called so.
    Text(Cow<'a, str>),
    /// A number. It is shown in its plain form: `1000`, `0.5`, never `1e3`.
    Number(f64),
    /// A text whoever shows it wrote, as a moment in the zone of its user or the
    /// name of a member. No choice of a selection is that of such a text: its
    /// letters are not the plugin's.
    Written(Cow<'a, str>),
}

/// The texts of a plugin in all of its languages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts(BTreeMap<String, Language>);

/// The file of one language, and where its messages are.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Language {
    source: String,
    /// In the order of their keys, of which each is there once.
    places: Vec<Place>,
}

/// A message or a term in a file, which has 256 KiB at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    start: u32,
    key_len: u32,
    len: u32,
}

/// What putting a text together took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    /// The pieces, the choices of a selection and the messages looked at.
    pub steps: usize,
    /// The characters written.
    pub characters: usize,
    /// The bytes of the messages that were read for it.
    pub source: usize,
    /// It is not all of the text: the budget or the writer was at its end.
    pub is_cut: bool,
}

impl Texts {
    /// Takes in a file that was checked. It may have a megabyte with the
    /// others, so this is not for a thread that draws.
    pub(crate) fn insert(&mut self, language: &str, source: String) {
        self.0.insert(language.to_owned(), Language::new(source));
    }

    /// The tags of the languages, in their order. English is among them.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The Fluent file of a language.
    #[must_use]
    pub fn source(&self, language: &str) -> Option<&str> {
        self.0.get(language).map(|language| &language.source[..])
    }

    /// Writes the message with this key: in this language (a tag such as
    /// `pt-BR`), or in `pt`, or in English, the first in which it says something.
    /// `None` if it does in none.
    ///
    /// What is missing stands in the text as Fluent writes it: `{$name}` for an
    /// argument, `{name}` for a message, `{-name}` for a term. A message that
    /// names itself is missing in itself. The text ends when `to` returns an
    /// error, or with the budget.
    pub fn write(
        &self,
        language: &str,
        key: &str,
        arguments: &[(&str, TextValue<'_>)],
        to: &mut impl Write,
    ) -> Option<Spent> {
        if key.starts_with('-') {
            return None;
        }
        let short = language.split('-').next().unwrap_or_default();
        let mut spent = Spent::default();
        for tag in [language, short, ENGLISH] {
            let file = self.0.get(tag);
            let Some(file) = file.filter(|file| file.place(key).is_some()) else {
                continue;
            };
            let mut teller = Teller {
                file,
                plurals: plurals_of(tag),
                to: &mut *to,
                spent,
                open: Vec::new(),
                depth: 0,
            };
            let told = teller.message(key, None, arguments);
            spent = teller.spent;
            // One of attributes alone says nothing, and the next is asked.
            if told != Ok(false) {
                spent.is_cut = told.is_err();
                return Some(spent);
            }
        }
        None
    }

    /// How many bytes of memory they take.
    #[must_use]
    pub fn held_bytes(&self) -> usize {
        let languages = self.0.values();
        languages
            .map(|one| one.source.len() + size_of_val(&one.places[..]))
            .sum()
    }

    /// The same as a text.
    #[must_use]
    pub fn say(
        &self,
        language: &str,
        key: &str,
        arguments: &[(&str, TextValue<'_>)],
    ) -> Option<String> {
        let mut text = String::new();
        self.write(language, key, arguments, &mut text)?;
        Some(text)
    }
}

impl Language {
    fn new(source: String) -> Self {
        let mut at = 0;
        let mut places = Vec::new();
        for (_, piece) in messages(&source) {
            let key_len = key_of(piece).len();
            if key_len > 0 {
                let [start, key_len, len] = [at, key_len, piece.len()].map(|number| number as u32);
                places.push(Place {
                    start,
                    key_len,
                    len,
                });
            }
            at += piece.len();
        }
        // Of two with one key the first counts, and this order is stable.
        let key = |place: &Place| place.key_in(&source);
        places.sort_by(|one, other| key(one).cmp(key(other)));
        places.dedup_by(|next, first| key(next) == key(first));
        Self { source, places }
    }

    fn place(&self, key: &str) -> Option<usize> {
        let order = |place: &Place| place.key_in(&self.source).cmp(key);
        self.places.binary_search_by(order).ok()
    }

    /// The source of a message.
    fn piece(&self, place: usize) -> &str {
        let place = self.places[place];
        &self.source[place.start as usize..][..place.len as usize]
    }
}

impl Place {
    fn key_in(self, source: &str) -> &str {
        &source[self.start as usize..][..self.key_len as usize]
    }
}

/// What a piece of a file defines: a message, or a term with its `-`. Empty for
/// a comment and for blank lines.
pub(crate) fn key_of(piece: &str) -> &str {
    let end = piece.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
    end.map_or(piece, |end| &piece[..end])
}

/// The rules of a language for its numbers. One that is not known has none, and
/// every number is `other` in it.
fn plurals_of(tag: &str) -> Option<PluralRules> {
    let tag: LanguageIdentifier = tag.parse().ok()?;
    let short = LanguageIdentifier::from_parts(tag.language, None, None, &[]);
    let rules = |tag| PluralRules::create(tag, PluralRuleType::CARDINAL).ok();
    rules(tag).or_else(|| rules(short))
}

/// The name of the category a finite number has.
fn category(plurals: Option<&PluralRules>, number: f64) -> &'static str {
    // Our own operands: the crate makes them of a text, where more digits than
    // these are an error.
    let digits = number.abs().to_string();
    let fraction = digits.split_once('.').map_or("", |(_, fraction)| fraction);
    let fraction = &fraction[..fraction.len().min(FRACTION_DIGITS)];
    let value = fraction.parse().unwrap_or(0);
    let operands = PluralOperands {
        n: number.abs(),
        i: number.abs() as u64,
        v: fraction.len(),
        w: fraction.len(),
        f: value,
        t: value,
    };
    let category = plurals.and_then(|plurals| plurals.select(operands).ok());
    match category.unwrap_or(PluralCategory::OTHER) {
        PluralCategory::ZERO => "zero",
        PluralCategory::ONE => "one",
        PluralCategory::TWO => "two",
        PluralCategory::FEW => "few",
        PluralCategory::MANY => "many",
        PluralCategory::OTHER => "other",
    }
}

/// The text ends here.
#[derive(Debug, PartialEq, Eq)]
struct End;

impl From<fmt::Error> for End {
    fn from(_: fmt::Error) -> Self {
        Self
    }
}

type Arguments<'a> = [(&'a str, TextValue<'a>)];

/// Puts one text together.
struct Teller<'a, W> {
    file: &'a Language,
    plurals: Option<PluralRules>,
    to: &'a mut W,
    spent: Spent,
    /// The messages that are being told, each inside the one before: where it
    /// is, and its attribute if it is that. No more than the depth.
    open: Vec<(usize, Option<String>)>,
    depth: usize,
}

impl<W: Write> Write for Teller<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let left = MAX_TEXT_CHARS - self.spent.characters;
        let end = text.char_indices().nth(left).map(|(end, _)| end);
        let fits = end.map_or(text, |end| &text[..end]);
        self.spent.characters += fits.chars().count();
        self.to.write_str(fits)?;
        if end.is_some() {
            return Err(fmt::Error);
        }
        Ok(())
    }
}

impl<W: Write> Teller<'_, W> {
    fn step(&mut self) -> Result<(), End> {
        if self.spent.steps == MAX_TEXT_STEPS {
            return Err(End);
        }
        self.spent.steps += 1;
        Ok(())
    }

    fn deeper(&mut self) -> Result<(), End> {
        if self.depth == MAX_TEXT_DEPTH {
            return Err(End);
        }
        self.depth += 1;
        Ok(())
    }

    /// Tells a message, a term or an attribute of a message. `false`: there is
    /// none, or it is being told already.
    fn message(
        &mut self,
        key: &str,
        attribute: Option<&str>,
        arguments: &Arguments<'_>,
    ) -> Result<bool, End> {
        self.step()?;
        let file = self.file;
        let Some(place) = file.place(key) else {
            return Ok(false);
        };
        let mut open = self.open.iter();
        if open.any(|(at, name)| *at == place && name.as_deref() == attribute) {
            return Ok(false);
        }
        let piece = file.piece(place);
        if piece.len() > MAX_TEXT_SOURCE_LEN - self.spent.source {
            return Err(End);
        }
        self.spent.source += piece.len();
        // It was read when it was checked: a mistake is not there.
        let Ok(parsed) = parser::parse(piece) else {
            return Ok(false);
        };
        let Some((value, attributes)) = parsed.body.iter().find_map(|entry| match entry {
            Entry::Message(message) => Some((message.value.as_ref(), &message.attributes)),
            Entry::Term(term) => Some((Some(&term.value), &term.attributes)),
            _ => None,
        }) else {
            return Ok(false);
        };
        let pattern = match attribute {
            None => value,
            Some(name) => {
                let mut attributes = attributes.iter();
                let found = attributes.find(|attribute| attribute.id.name == name);
                found.map(|attribute| &attribute.value)
            }
        };
        let Some(pattern) = pattern else {
            return Ok(false);
        };
        self.open.push((place, attribute.map(str::to_owned)));
        self.pattern(pattern, arguments)?;
        self.open.pop();
        Ok(true)
    }

    fn pattern(&mut self, pattern: &Pattern<&str>, arguments: &Arguments<'_>) -> Result<(), End> {
        self.deeper()?;
        for element in &pattern.elements {
            self.step()?;
            match element {
                PatternElement::TextElement { value } => self.write_str(value)?,
                PatternElement::Placeable { expression } => {
                    self.expression(expression, arguments)?;
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn expression(
        &mut self,
        expression: &Expression<&str>,
        arguments: &Arguments<'_>,
    ) -> Result<(), End> {
        let (selector, variants) = match expression {
            Expression::Inline(inline) => return self.inline(inline, arguments),
            Expression::Select { selector, variants } => (selector, variants),
        };
        let selected = value_of(selector, arguments);
        let mut chosen = None;
        for variant in variants {
            self.step()?;
            let is_it = |value| is_choice(&variant.key, value, self.plurals.as_ref());
            if selected.as_ref().is_some_and(is_it) {
                chosen = Some(variant);
                break;
            }
            if variant.default {
                chosen = Some(variant);
            }
        }
        // The parser sees to it that one is the default.
        chosen.map_or(Ok(()), |variant| self.pattern(&variant.value, arguments))
    }

    fn inline(
        &mut self,
        inline: &InlineExpression<&str>,
        arguments: &Arguments<'_>,
    ) -> Result<(), End> {
        let is_there = match inline {
            InlineExpression::StringLiteral { value } => {
                unicode::unescape_unicode(self, value)?;
                true
            }
            InlineExpression::NumberLiteral { .. } | InlineExpression::VariableReference { .. } => {
                match value_of(inline, arguments) {
                    Some(TextValue::Text(text) | TextValue::Written(text)) => {
                        self.write_str(&text)?;
                    }
                    Some(TextValue::Number(number)) => write!(self, "{number}")?,
                    None => self.missing(inline)?,
                }
                true
            }
            InlineExpression::MessageReference { id, attribute } => {
                let attribute = attribute.as_ref().map(|attribute| attribute.name);
                self.message(id.name, attribute, arguments)?
            }
            // A term is given no arguments, so it has none.
            InlineExpression::TermReference { id, .. } => {
                self.message(&format!("-{}", id.name), None, &[])?
            }
            InlineExpression::Placeable { expression } => {
                self.step()?;
                self.deeper()?;
                self.expression(expression, arguments)?;
                self.depth -= 1;
                true
            }
            // It is in no file that was checked.
            InlineExpression::FunctionReference { .. } => false,
        };
        if !is_there {
            self.missing(inline)?;
        }
        Ok(())
    }

    /// Writes what is not there as it stands in the file.
    fn missing(&mut self, inline: &InlineExpression<&str>) -> fmt::Result {
        match inline {
            InlineExpression::VariableReference { id } => write!(self, "{{${}}}", id.name),
            InlineExpression::MessageReference {
                id,
                attribute: Some(attribute),
            } => write!(self, "{{{}.{}}}", id.name, attribute.name),
            InlineExpression::MessageReference { id, .. } => write!(self, "{{{}}}", id.name),
            InlineExpression::TermReference { id, .. } => write!(self, "{{-{}}}", id.name),
            InlineExpression::FunctionReference { id, .. } => write!(self, "{{{}()}}", id.name),
            InlineExpression::NumberLiteral { value } => write!(self, "{{{value}}}"),
            InlineExpression::StringLiteral { .. } | InlineExpression::Placeable { .. } => Ok(()),
        }
    }
}

/// The value of a variable or a literal. A number that is none, or beyond all
/// that there are, is missing.
fn value_of<'a>(
    inline: &InlineExpression<&'a str>,
    arguments: &'a Arguments<'_>,
) -> Option<TextValue<'a>> {
    let value = match inline {
        InlineExpression::StringLiteral { value } => {
            TextValue::Text(unicode::unescape_unicode_to_string(value))
        }
        InlineExpression::NumberLiteral { value } => TextValue::Number(value.parse().ok()?),
        InlineExpression::VariableReference { id } => {
            let argument = arguments.iter().find(|(name, _)| *name == id.name);
            match &argument?.1 {
                TextValue::Text(text) => TextValue::Text(Cow::Borrowed(text)),
                TextValue::Number(number) => TextValue::Number(*number),
                TextValue::Written(text) => TextValue::Written(Cow::Borrowed(text)),
            }
        }
        _ => return None,
    };
    Some(value).filter(|value| !matches!(value, TextValue::Number(number) if !number.is_finite()))
}

/// Whether a choice of a selection is that of this value: of a number by its
/// value or by its category, of a text by its letters, of a written one never.
fn is_choice(key: &VariantKey<&str>, value: &TextValue<'_>, plurals: Option<&PluralRules>) -> bool {
    match (key, value) {
        (VariantKey::Identifier { name }, TextValue::Text(text)) => name == text,
        (VariantKey::Identifier { name }, TextValue::Number(number)) => {
            *name == category(plurals, *number)
        }
        (VariantKey::NumberLiteral { value }, TextValue::Number(number)) => {
            value.parse() == Ok(*number)
        }
        (VariantKey::NumberLiteral { .. }, TextValue::Text(_)) | (_, TextValue::Written(_)) => {
            false
        }
    }
}

/// What a message or a term uses of Fluent that a plugin does not have, in
/// words. It goes as deep as the brackets, which are counted before.
pub(crate) fn unknown_in(entry: &Entry<&str>) -> Option<&'static str> {
    let (value, attributes) = match entry {
        Entry::Message(message) => (message.value.as_ref(), &message.attributes),
        Entry::Term(term) => (Some(&term.value), &term.attributes),
        _ => return None,
    };
    let attributes = attributes.iter().map(|attribute| &attribute.value);
    let mut patterns = value.into_iter().chain(attributes);
    patterns.find_map(unknown_in_pattern)
}

fn unknown_in_pattern(pattern: &Pattern<&str>) -> Option<&'static str> {
    pattern.elements.iter().find_map(|element| match element {
        PatternElement::TextElement { .. } => None,
        PatternElement::Placeable { expression } => unknown_in_expression(expression),
    })
}

fn unknown_in_expression(expression: &Expression<&str>) -> Option<&'static str> {
    let (selector, variants) = match expression {
        Expression::Inline(inline) => return unknown_in_inline(inline),
        Expression::Select { selector, variants } => (selector, variants),
    };
    let is_known = matches!(
        selector,
        InlineExpression::StringLiteral { .. }
            | InlineExpression::NumberLiteral { .. }
            | InlineExpression::VariableReference { .. }
    );
    if !is_known {
        return Some("a selection by something else than a variable or a literal");
    }
    let mut values = variants.iter().map(|variant| &variant.value);
    values.find_map(unknown_in_pattern)
}

fn unknown_in_inline(inline: &InlineExpression<&str>) -> Option<&'static str> {
    match inline {
        InlineExpression::FunctionReference { .. } => Some("a function"),
        InlineExpression::TermReference {
            arguments: Some(_), ..
        } => Some("a term with arguments"),
        InlineExpression::TermReference {
            attribute: Some(_), ..
        } => Some("an attribute of a term"),
        InlineExpression::Placeable { expression } => unknown_in_expression(expression),
        _ => None,
    }
}
