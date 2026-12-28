//! A warning inside a card of the settings, with the button that does
//! something about it, where something can be done.

use lurq::{
    components::{Button, Row},
    layout::Alignment,
};

use super::{
    control::control,
    icon::{Icon, icon},
    surface::{FILL, surfaced},
};
use crate::theme::{
    Animated, Surface, TextRole, Tokens,
    tokens::RADIUS_CHIP,
    typography::{paragraph, text},
};

/// Height of a notice whose sentence takes one line.
pub(super) const NOTICE: f32 = 38.0;

/// Space beside the edge: at the text, and at a button.
const BESIDE_TEXT: f32 = 12.0;
const BESIDE_BUTTON: f32 = 5.0;

pub(super) fn notice(
    tokens: &Tokens,
    id: &str,
    said: &str,
    button: impl Into<Option<Button>>,
) -> Row {
    let button = button.into();
    let right = if button.is_some() {
        BESIDE_BUTTON
    } else {
        BESIDE_TEXT
    };
    let notice = surfaced!(
        Row::new()
            .id(id.to_owned())
            .width(FILL)
            .min_height(NOTICE)
            .padding_left(BESIDE_TEXT)
            .padding_right(right)
            .padding_vertical(5.0)
            .spacing(10.0)
            .align_items(Alignment::Center),
        tokens.card
    )
    .child(icon(Icon::Warning, 14.0, tokens.idle))
    .child(
        paragraph(TextRole::Caption, tokens.text_secondary, said)
            .id(format!("{id}-text"))
            .flex(1.0),
    );
    match button {
        Some(button) => notice.child(button),
        None => notice,
    }
}

/// The button of a [`notice`].
pub(super) fn notice_button(tokens: &Tokens, id: &str, label: &str) -> Button {
    surfaced!(
        control(tokens)
            .id(id.to_owned())
            .height(28.0)
            .padding_horizontal(10.0)
            .align_items(Alignment::Center)
            .hover_tint(tokens.control_hover.fill),
        Surface {
            radius: RADIUS_CHIP,
            ..tokens.control
        }
    )
    .child(text(TextRole::CaptionStrong, tokens.text, label))
}
