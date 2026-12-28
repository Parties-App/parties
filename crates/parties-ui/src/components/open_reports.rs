//! How many reports nobody has settled yet, wherever the way to them is: a
//! number at the end of a row, and a dot on the button of a menu. Both are
//! there only for who may read the reports.

use lurq::{
    components::{Rect, Row, Stack},
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    control::{Role, Said},
    surface::surfaced,
};
use crate::{
    model::Access,
    msg,
    theme::{Surface, TextRole, Tokens, typography::fixed},
};

/// Height of the number.
const COUNT: f32 = 18.0;

/// Where the dot stands on its button, and how large it is.
#[derive(Clone, Copy)]
pub(crate) struct Dot {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) side: f32,
}

/// The number at the end of a row that leads to the reports, in `role`.
pub(crate) fn open_count(
    tokens: &Tokens,
    role: TextRole,
    id: &'static str,
    access: &Access,
) -> Option<Row> {
    let count = access.open_reports_label()?;
    let chip = Row::new()
        .min_height(COUNT)
        .min_width(COUNT + 4.0)
        .padding_horizontal(6.0)
        .align_items(Alignment::Center)
        .justify(Justify::Center);
    let round = Surface {
        radius: COUNT / 2.0,
        ..tokens.chip_mine
    };
    let words = fixed(role, tokens.accent_text, &count).id(id);
    Some(surfaced!(chip, round).child(words))
}

/// `button`, the one of the menu that leads to the reports, with a dot on it
/// while some are open.
pub(crate) fn with_dot(tokens: &Tokens, open: u32, dot: Dot, button: impl Into<Element>) -> Stack {
    let button = Stack::new().overflow_visible().child(button);
    if open == 0 {
        return button;
    }
    button.child(
        Row::new()
            .child(
                Rect::new(dot.side, dot.side)
                    .rounded(dot.side / 2.0)
                    .background(tokens.accent),
            )
            .id("party-more-reports")
            .role(Role::Status)
            .called(&msg::party_more_reports(open))
            .pointer_events_none()
            .absolute(dot.left, dot.top, dot.side, dot.side),
    )
}
