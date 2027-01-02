//! Texts a person reads, and stretches of time that are shown as they pass.
//!
//! A text is [plain](Text::Plain), as a name or a number is, or a
//! [`message`] of the plugin's own language files (`l10n/<language>.ftl`),
//! which the client of each user writes in their language.

pub use crate::wit::types::{Argument, ArgumentValue, Message, Moment, MomentPart, Text, Timed};

use parties_proto::limits::{MAX_PLUGIN_MOMENT_MS, MAX_PLUGIN_TEXT_ARGUMENTS};

use crate::wit::types::MemberId;

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::Plain(text.to_owned())
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

impl From<Message> for Text {
    fn from(message: Message) -> Self {
        Self::Message(message)
    }
}

/// The message of this id in the language files. What stands there as `{ $who }`
/// is given by its name:
///
/// ```
/// use parties_plugin::text::message;
///
/// // rang-last = { $who } rang, for the { $count }th time.
/// let text = message("rang-last").member("who", 7).number("count", 3);
/// # let _ = text;
/// ```
#[must_use]
pub fn message(id: impl Into<String>) -> Message {
    Message {
        id: id.into(),
        arguments: Vec::new(),
    }
}

impl Message {
    fn with(mut self, name: impl Into<String>, value: ArgumentValue) -> Self {
        let name = name.into();
        self.arguments.push(Argument { name, value });
        self
    }

    /// A text. In a selection it takes the choice that is called so.
    #[must_use]
    pub fn text(self, name: impl Into<String>, text: impl Into<String>) -> Self {
        self.with(name, ArgumentValue::Text(text.into()))
    }

    /// A number. What an `f64` cannot say exactly, above 2^53, is rounded.
    #[must_use]
    pub fn number(self, name: impl Into<String>, number: impl IntoNumber) -> Self {
        self.with(name, ArgumentValue::Number(number.into_number()))
    }

    /// A member. The client writes the name.
    #[must_use]
    pub fn member(self, name: impl Into<String>, member: MemberId) -> Self {
        self.with(name, ArgumentValue::Member(member))
    }

    /// A moment in the time of the party. The client writes it as it writes
    /// the times of messages in the chat.
    #[must_use]
    pub fn moment(self, name: impl Into<String>, at_ms: u64, part: MomentPart) -> Self {
        self.with(name, ArgumentValue::Moment(Moment { at_ms, part }))
    }
}

/// A number for a text, of any kind.
pub trait IntoNumber {
    /// The nearest `f64`.
    fn into_number(self) -> f64;
}

macro_rules! numbers {
    ($($kind:ty)*) => {
        $(impl IntoNumber for $kind {
            fn into_number(self) -> f64 {
                self as f64
            }
        })*
    };
}

numbers!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize f32 f64);

/// From one moment of the party to another. One that would end before it
/// begins is over at its start.
#[must_use]
pub fn timed(start_ms: u64, end_ms: u64) -> Timed {
    Timed {
        start_ms,
        end_ms: end_ms.max(start_ms),
        paused_at_ms: None,
    }
}

impl Timed {
    /// It stands still at this moment, which lies within it.
    #[must_use]
    pub fn paused_at(mut self, at_ms: u64) -> Self {
        self.paused_at_ms = Some(at_ms.min(self.end_ms).max(self.start_ms));
        self
    }
}

/// Cuts a text to what is allowed where it goes, and makes its numbers such:
/// a text a stranger wrote must not take the page with it. Nor must a message
/// that names a player in each argument, when one more comes: it keeps the
/// first eight.
pub(crate) fn mend(text: &mut Text, most: usize) {
    match text {
        Text::Plain(text) => cut(text, most),
        Text::Message(message) => {
            message.arguments.truncate(MAX_PLUGIN_TEXT_ARGUMENTS);
            for argument in &mut message.arguments {
                match &mut argument.value {
                    ArgumentValue::Text(text) => cut(text, most),
                    ArgumentValue::Number(number) if !number.is_finite() => *number = 0.0,
                    ArgumentValue::Moment(moment) => {
                        moment.at_ms = moment.at_ms.min(MAX_PLUGIN_MOMENT_MS);
                    }
                    ArgumentValue::Number(_) | ArgumentValue::Member(_) => {}
                }
            }
        }
    }
}

/// Makes a stretch of time one that can be shown, as [`timed`] and
/// [`Timed::paused_at`] do. Its fields can be written by themselves.
pub(crate) fn mend_time(time: &mut Timed) {
    let mended = timed(time.start_ms, time.end_ms);
    *time = match time.paused_at_ms {
        Some(at_ms) => mended.paused_at(at_ms),
        None => mended,
    };
}

/// Cuts a text to so many characters.
pub(crate) fn cut(text: &mut String, most: usize) {
    if let Some((end, _)) = text.char_indices().nth(most) {
        text.truncate(end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_characters() {
        let mut text = Text::from("Олена♠♠♠");
        mend(&mut text, 6);
        assert_eq!(text, Text::from("Олена♠"));
        mend(&mut text, 6);
        assert_eq!(text, Text::from("Олена♠"));
    }

    #[test]
    fn what_a_message_is_given_keeps_the_rules_of_a_page() {
        let mut text = message("m")
            .text("a", "long")
            .number("b", f64::NAN)
            .number("c", 7_u64)
            .moment("d", u64::MAX, MomentPart::Day)
            .into();
        mend(&mut text, 2);
        let kept = message("m")
            .text("a", "lo")
            .number("b", 0)
            .number("c", 7)
            .moment("d", MAX_PLUGIN_MOMENT_MS, MomentPart::Day);
        assert_eq!(text, kept.into());

        let of = |count: u32| (0..count).fold(message("m"), |all, one| all.number("n", one));
        let mut text = of(20).into();
        mend(&mut text, 2);
        assert_eq!(text, of(8).into());
    }

    #[test]
    fn a_stretch_of_time_ends_behind_its_start_and_stands_within_it() {
        assert_eq!(timed(5, 3), timed(5, 5));
        assert_eq!(timed(5, 9).paused_at(20).paused_at_ms, Some(9));
        assert_eq!(timed(5, 9).paused_at(1).paused_at_ms, Some(5));

        let mut wrong = Timed {
            start_ms: 100,
            end_ms: 50,
            paused_at_ms: Some(20),
        };
        mend_time(&mut wrong);
        assert_eq!(wrong, timed(100, 100).paused_at(100));
        for right in [timed(5, 9), timed(5, 9).paused_at(7)] {
            let mut mended = right;
            mend_time(&mut mended);
            assert_eq!(mended, right);
        }
    }
}
