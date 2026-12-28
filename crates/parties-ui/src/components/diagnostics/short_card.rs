//! The diagnostics card of a stream whose picture is small ([`short_card`]):
//! how it is doing, and what the graphs of the card stand at now.

use lurq::{
    components::{Button, Column, Rect, Row, Spacer},
    layout::Alignment,
    node::Element,
};

use super::health_color;
use crate::{
    components::{
        icon::Icon,
        icon_button,
        surface::{FILL, surfaced},
    },
    model::{Graph, StreamCard},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::{RADIUS_CHIP, RADIUS_CONTROL},
        typography::text,
    },
};

/// The most lines it has under its first one.
pub(crate) const SHORT_CARD_LINES: usize = 4;
pub(crate) const SHORT_CARD_WIDTH: f32 = 184.0;
const PADDING: f32 = 8.0;
const SPACING: f32 = 4.0;
/// The first line is as high as the close button, which is a square.
const FIRST_LINE: f32 = 20.0;
const LINE: f32 = 16.0;
const DOT: f32 = 8.0;

/// How high the card is with so many `lines` under its first one.
pub(crate) const fn short_card_height(lines: usize) -> f32 {
    2.0 * PADDING + FIRST_LINE + lines as f32 * (SPACING + LINE)
}

/// The button that closes a card, before it knows what a press does. It is
/// called `{id}-close`.
pub(super) fn close_button(tokens: &Tokens, id: &str) -> Button {
    icon_button(
        tokens,
        Icon::Close,
        12.0,
        tokens.text_muted,
        (FIRST_LINE, FIRST_LINE),
        RADIUS_CHIP,
        tokens.row_hover.fill,
    )
    .id(format!("{id}-close"))
}

/// The short card of `shown` with the first `lines` of its graphs. `id` names
/// it and everything in it, as it does the parts of the full card.
pub(super) fn short_card(
    tokens: &Tokens,
    id: &str,
    shown: &StreamCard,
    lines: usize,
    close: Element,
) -> Column {
    // What is sent does not freeze, and before the first numbers nothing is
    // known of what arrives.
    let head = shown.recent_freezes.map_or_else(
        || msg::diagnostics_title().to_owned(),
        msg::stream_line_freezes,
    );
    let first = Row::new()
        .width(FILL)
        .height(FIRST_LINE)
        .spacing(6.0)
        .align_items(Alignment::Center)
        .child(
            Rect::new(DOT, DOT)
                .rounded(DOT / 2.0)
                .background(health_color(tokens, shown.health)),
        )
        .child(text(TextRole::Caption, tokens.text_secondary, &head).id(format!("{id}-freezes")))
        .child(Spacer::new().flex(1.0))
        .child(close);
    let card = surfaced!(
        Column::new()
            .id(id)
            .width(SHORT_CARD_WIDTH)
            .padding(PADDING)
            .spacing(SPACING)
            .backdrop_blur(tokens.menu.backdrop_blur),
        Surface {
            radius: RADIUS_CONTROL,
            ..tokens.overlay_panel
        }
    );
    shown
        .graphs
        .iter()
        .take(lines)
        .fold(card.child(first), |card, graph| {
            card.child(line(tokens, id, graph))
        })
}

/// What a graph stands at now, called as in the full card.
fn line(tokens: &Tokens, id: &str, graph: &Graph) -> Row {
    Row::new()
        .width(FILL)
        .height(LINE)
        .spacing(8.0)
        .align_items(Alignment::Center)
        .child(text(TextRole::Code, tokens.text_muted, graph.label))
        .child(Spacer::new().flex(1.0))
        .child(
            text(TextRole::Code, tokens.text, &graph.now)
                .id(format!("{id}-graph-{}-now", graph.key)),
        )
}
