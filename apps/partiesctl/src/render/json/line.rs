//! The line a JSON value is printed as.

use core::fmt::Write as _;

use serde_json::Value;

use crate::text::is_hidden;

/// A JSON value on one line, with its line end. Every character a terminal
/// would act on is an escape: the serializer escapes the control characters
/// below U+0020, and what [`is_hidden`] names besides them is written as
/// `\uXXXX` here. Such a character can only stand inside a string, so the
/// value reads back unchanged.
#[must_use]
pub fn line(value: &Value) -> String {
    let text = value.to_string();
    let mut escaped = String::with_capacity(text.len() + 1);
    for character in text.chars() {
        if is_hidden(character) {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                // Writing to a `String` cannot fail.
                let _ = write!(escaped, "\\u{unit:04x}");
            }
        } else {
            escaped.push(character);
        }
    }
    escaped.push('\n');
    escaped
}
