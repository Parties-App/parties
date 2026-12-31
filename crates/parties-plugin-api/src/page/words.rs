//! What the texts, the keys and the values of a page may be made of
//! (docs/architecture/21-plugins.md, section 5.2).
//!
//! What names something has no character in it that no name has, and a page in
//! which it does breaks a rule. What a person reads is mended.

use std::borrow::Cow;

use parties_proto::plugins::{self, Lines, readable};
use parties_proto::text::is_forbidden_in_names;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;

use super::{Element, Node, NodeFault, Text};
use crate::limits::{MAX_PAGE_KEY_LEN, MAX_PAGE_TEXT_CHARS};
use crate::shown::shown;

/// Whether a node can have this key.
pub(super) fn is_key(key: &str) -> bool {
    (1..=MAX_PAGE_KEY_LEN).contains(&key.len()) && is_name(key)
}

fn is_name(name: &str) -> bool {
    !name.contains(is_forbidden_in_names)
}

/// Whether this can be in a field that takes `most` characters. What a page
/// writes into one and what a person does are held to the same, so that a page
/// can always give back what it heard.
pub(super) fn fits_field(text: &str, most: u16) -> bool {
    let most = usize::from(most);
    // Four bytes are the most of a character, so few texts are counted.
    text.len() <= most * 4 && text.chars().count() <= most
}

/// Checks a text of a node, before [`clean`] and as long as it is then.
pub(super) fn check_text(text: &Text) -> Result<(), NodeFault> {
    plugins::check_text(text, MAX_PAGE_TEXT_CHARS).map_err(NodeFault::Text)?;
    let Some(Kind::Message(message)) = &text.kind else {
        return Ok(());
    };
    let arguments = message.arguments.iter();
    let arguments = arguments.map(|argument| ("an argument", &argument.name));
    for (what, name) in std::iter::once(("a message", &message.id)).chain(arguments) {
        if !is_name(name) {
            return Err(NodeFault::Name(what, shown(name)));
        }
    }
    Ok(())
}

/// Leaves of what a person reads of a node what can be read. Only a text by
/// itself has several lines; the others stand on something or are read out.
pub(super) fn clean(node: &mut Node) {
    let lines = match node.element {
        Element::Text(_) => Lines::Many,
        _ => Lines::One,
    };
    if let Element::TextField(field) = &mut node.element {
        mend(&mut field.value, Lines::One);
    }
    if let Some(name) = &mut node.name {
        clean_text(name, Lines::One);
    }
    if let Some(text) = node.element.text_mut() {
        clean_text(text, lines);
    }
}

/// Whether nothing is left of a text. Of a message nobody here can say.
pub(super) fn is_empty(text: &Text) -> bool {
    matches!(&text.kind, Some(Kind::Plain(text)) if text.is_empty())
}

fn clean_text(text: &mut Text, lines: Lines) {
    match &mut text.kind {
        None => {}
        Some(Kind::Plain(text)) => mend(text, lines),
        Some(Kind::Message(message)) => {
            for argument in &mut message.arguments {
                if let Some(Value::Text(text)) = &mut argument.value {
                    mend(text, lines);
                }
            }
        }
    }
}

fn mend(text: &mut String, lines: Lines) {
    if let Cow::Owned(read) = readable(text, lines) {
        *text = read;
    }
}
