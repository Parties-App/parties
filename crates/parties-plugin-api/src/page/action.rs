//! What a person does on a page.

use super::words::{fits_field, is_key};
use crate::limits::MAX_FIELD_CHARS;

/// What a person did, with the key of the node they did it to. The node may be
/// gone by the time the plugin hears of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A button was pressed.
    Pressed(String),
    /// A text field has this in it now.
    Typed(String, String),
    /// Enter was pressed in one.
    Entered(String, String),
    /// A slider stands here now.
    Moved(String, f32),
    /// A toggle was turned on or off.
    Toggled(String, bool),
    /// Something in a list whose things can be moved is to stand before this
    /// other one, or at the end. The page has it where it was, which may be
    /// just there: its plugin may have heard of an earlier move the page does
    /// not show yet.
    MovedTo(String, Option<String>),
}

impl Action {
    /// The key of the node.
    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            Self::Pressed(key)
            | Self::Typed(key, _)
            | Self::Entered(key, _)
            | Self::Moved(key, _)
            | Self::Toggled(key, _)
            | Self::MovedTo(key, _) => key,
        }
    }

    /// Whether a person can have done this: a key no page can have, a text that
    /// is too long for any field and a number that is none come from somebody
    /// else. Whether there is such a place in a list is for the page to say
    /// ([`Page::takes`](super::Page::takes)).
    #[must_use]
    pub fn is_possible(&self) -> bool {
        let fits = match self {
            Self::Typed(_, text) | Self::Entered(_, text) => fits_field(text, MAX_FIELD_CHARS),
            Self::Moved(_, value) => value.is_finite(),
            Self::MovedTo(_, before) => before.as_deref().is_none_or(is_key),
            Self::Pressed(_) | Self::Toggled(..) => true,
        };
        fits && is_key(self.key())
    }

    /// Whether this says everything `earlier` said: only the last value of a
    /// field, of a slider and of the place of a thing counts.
    #[must_use]
    pub fn replaces(&self, earlier: &Self) -> bool {
        match (self, earlier) {
            (Self::Typed(key, _), Self::Typed(other, _))
            | (Self::Moved(key, _), Self::Moved(other, _))
            | (Self::MovedTo(key, _), Self::MovedTo(other, _)) => key == other,
            _ => false,
        }
    }
}
