//! The two shapes of button a phone has: one that shows an icon, and one as
//! wide as what it stands in.

use lurq::{
    app::events::MouseEvent,
    components::Button,
    layout::{Alignment, layout_kind::Justify, text_style::TextAlign},
    node::{color::Color, dimension::Dimension},
};

use super::frame::{GAP, ICON, MARGIN, TARGET};
use crate::{
    commands::Command,
    components::{
        control::{INERT, Off, control},
        icon::{Icon, icon},
        icon_button,
        surface::{FILL, surfaced},
    },
    theme::{
        Animated, Surface, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// Height of a wide button.
pub(super) const WIDE: f32 = 52.0;
/// Above and under the words of one that grows with them.
const OVER_WORDS: f32 = 12.0;

/// A button that shows `glyph`, as large as a finger needs it, on a surface
/// and in a colour. The caller names it and says what it does.
pub(super) fn icon_target(
    tokens: &Tokens,
    (surface, color): (Surface, Color),
    glyph: Icon,
) -> Button {
    surfaced!(
        icon_button(
            tokens,
            glyph,
            ICON,
            color,
            (TARGET, TARGET),
            RADIUS_CONTROL,
            surface.fill,
        ),
        surface
    )
}

/// A button over the whole width, with `label` in the middle of it, after
/// `glyph` if it has one.
pub(super) fn wide_button(
    tokens: &Tokens,
    look: (Surface, Color),
    glyph: Option<Icon>,
    label: &str,
) -> Button {
    wide(tokens, look, glyph).child(text(TextRole::LabelStrong, look.1, label))
}

/// [`wide_button`] that grows with its words where they are drawn large, and
/// takes a second line for them.
pub(super) fn growing_button(
    tokens: &Tokens,
    look: (Surface, Color),
    glyph: Option<Icon>,
    label: &str,
) -> Button {
    let words = paragraph(TextRole::LabelStrong, look.1, label)
        .text_align(TextAlign::Center)
        .flex_shrink(1.0);
    wide(tokens, look, glyph)
        .height(Dimension::Auto)
        .min_height(WIDE)
        .padding_vertical(OVER_WORDS)
        .child(words)
}

/// What the wide buttons are without their words.
fn wide(tokens: &Tokens, (surface, color): (Surface, Color), glyph: Option<Icon>) -> Button {
    let mut button = surfaced!(
        control(tokens)
            .width(FILL)
            .height(WIDE)
            .padding_horizontal(MARGIN)
            .spacing(GAP)
            .align_items(Alignment::Center)
            .justify(Justify::Center),
        // The corners are of the shape, whatever the surface has elsewhere.
        Surface {
            radius: RADIUS_CONTROL,
            ..surface
        }
    );
    if surface == tokens.send {
        // The ring is of the accent and would not show on it.
        button = button.ringed(tokens.on_accent);
    }
    if let Some(glyph) = glyph {
        button = button.child(icon(glyph, ICON, color));
    }
    button
}

/// [`ShellModel::command`] of a control that is pressed while a message is
/// written: the keyboard stays.
pub(super) fn goes_on(
    model: &ShellModel,
    command: Command,
) -> impl Fn(MouseEvent) + Send + Sync + 'static {
    let model = model.clone();
    move |event: MouseEvent| {
        event.stop_propagation();
        model.pressed(&event);
        model.dispatch(command.clone());
    }
}

/// `button` as it is while it can do nothing, or with what a press does.
pub(super) fn able(
    button: Button,
    is_able: bool,
    act: impl Fn(MouseEvent) + Send + Sync + 'static,
) -> Button {
    if is_able {
        button.on_click(act)
    } else {
        deaf(button)
    }
}

/// `button` as it is while it can do nothing.
pub(super) fn deaf(button: Button) -> Button {
    button.class("dim").opacity(INERT).off()
}
