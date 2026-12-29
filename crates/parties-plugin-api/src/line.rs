//! A text that is shown just as its file has it: one line of plain
//! characters.

use std::borrow::Cow;

use parties_proto::text::TextError;

/// Why such a text is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LineError {
    /// It breaks the rule for what it is.
    #[error(transparent)]
    Rule(#[from] TextError),
    /// It is not in its normal form.
    #[error("it starts or ends with white space or a line break, or is not in Unicode's form NFC")]
    NotNormal,
}

/// Holds `text` to one of the rules of `parties_proto::text`.
///
/// Those rules trim a text and compose its letters, look at the outcome and
/// give it back to be used. Here the text itself is used later, by whoever
/// reads the file: so it has to be that outcome already. A line break in
/// front of it, or five hundred behind it, would pass otherwise.
pub(crate) fn check(
    text: &str,
    rule: impl Fn(&str) -> Result<Cow<'_, str>, TextError>,
) -> Result<(), LineError> {
    if rule(text)? == text {
        Ok(())
    } else {
        Err(LineError::NotNormal)
    }
}
