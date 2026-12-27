//! A warning inside a card of the settings, with the button that does
//! something about it.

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

pub(super) fn notice(tokens: &Tokens, id: &str, said: &str, button: Button) -> Row {
    surfaced!(
        Row::new()
            .id(id.to_owned())
            .width(FILL)
            .min_height(NOTICE)
            .padding_left(12.0)
            .padding_right(5.0)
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
    )
    .child(button)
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
