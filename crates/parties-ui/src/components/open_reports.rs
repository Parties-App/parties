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
/// Side of the dot, and how far it reaches past the corner of its button.
const DOT: f32 = 8.0;

/// The number at the end of a row that leads to the reports.
pub(crate) fn open_count(tokens: &Tokens, id: &'static str, access: &Access) -> Option<Row> {
    let count = access.open_reports_label()?;
    let chip = Row::new()
        .height(COUNT)
        .min_width(COUNT + 4.0)
        .padding_horizontal(6.0)
        .align_items(Alignment::Center)
        .justify(Justify::Center);
    let round = Surface {
        radius: COUNT / 2.0,
        ..tokens.chip_mine
    };
    let words = fixed(TextRole::CaptionStrong, tokens.accent_text, &count).id(id);
    Some(surfaced!(chip, round).child(words))
}

/// `button`, the one of the menu that leads to the reports, with a dot at
/// its corner while some are open.
pub(crate) fn with_dot(tokens: &Tokens, open: u32, button: impl Into<Element>) -> Stack {
    let button = Stack::new().overflow_visible().child(button);
    if open == 0 {
        return button;
    }
    button.child(
        Row::new()
            .child(
                Rect::new(DOT, DOT)
                    .rounded(DOT / 2.0)
                    .background(tokens.accent),
            )
            .id("party-more-reports")
            .role(Role::Status)
            .called(&msg::party_more_reports(open))
            .pointer_events_none()
            .absolute(20.0, 0.0, DOT, DOT),
    )
}
