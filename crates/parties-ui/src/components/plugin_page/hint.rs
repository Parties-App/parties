//! The hint of a button that shows a symbol and no words.
//!
//! It is drawn over the window, as those of the client are, and looks like
//! them. So it is short, a line of [`MAX_HINT`] characters, and stays inside of
//! the page: a page says no more in it than what a button does, and nothing
//! beside itself.

use lurq::{
    app::{
        ctx::{Overlay, Placement},
        events::MouseEvent,
    },
    components::{Button, Rect, Row},
    layout::Alignment,
    node::{Element as Built, HitTestBehavior, padding::Padding},
};

use super::{
    node::{Drawing, NodeView},
    on_screen::Beside,
    words::short,
};
use crate::theme::{TextRole, tokens::RADIUS_CHIP, typography::text};

/// The most characters, as people see them, that it has.
const MAX_HINT: usize = 60;
const HEIGHT: f32 = 26.0;
const PADDING: f32 = 10.0;
/// Of the padding at the right. The toolkit measures it, and lays it out again in
/// what that came to less the padding: a hair less than the words need, and it
/// would cut them for that.
const SPARE: f32 = 1.0;
/// Between it and its button, and between it and the edge of the page.
const GAP: f32 = 6.0;

/// `place` with what it is called above it, once the pointer rested on it, or as
/// soon as the keyboard is there.
pub(super) fn with_hint(place: Button, view: &NodeView, of: &Drawing<'_>) -> Button {
    let (rest, stirs, presses) = (view.rest(), view.rest(), view.rest());
    let (left, pressed) = (view.lit.clone(), view.lit.clone());
    let place = place
        .on_mouse_enter(move || {
            if let Some(rest) = &rest {
                rest.restart();
            }
        })
        .on_mouse_leave(move || {
            if let Some(rest) = &stirs {
                rest.cancel();
            }
            left.set(false);
        })
        .on_mouse_down_passive(move |_: MouseEvent| {
            if let Some(rest) = &presses {
                rest.cancel();
            }
            pressed.set(false);
        });
    let is_shown = view.lit.get();
    match is_shown.then(|| hint(view, of)).flatten() {
        Some((hint, probe)) => place.child(hint).with_children(probe),
        None => place,
    }
}

/// `None` in a page that is too small for one, and for a button nobody sees. Its
/// words are never dimmed, however pale the button is.
fn hint(view: &NodeView, of: &Drawing<'_>) -> Option<(Overlay, Option<Built>)> {
    let page = &of.board.board().place;
    let widest = page.width() - 2.0 * (GAP + PADDING);
    let has_room = widest > 0.0 && page.height() >= HEIGHT + 2.0 * GAP;
    if !has_room || !of.is_seen {
        return None;
    }
    let padding = of.node.style.padding;
    let beside = Beside::of(view, of, (padding.left, padding.top))?;
    let menu = of.paint.full.menu.opaque();
    let words = short(of.seen.text(), MAX_HINT);
    let words = text(TextRole::Caption, of.paint.full.text, &words);
    let words = words.max_width(widest).flex_shrink(0.0);
    let hint = Row::new()
        .class("hint")
        .height(HEIGHT)
        .padding_custom(Padding {
            left: PADDING.into(),
            right: (PADDING - SPARE).into(),
            ..Padding::default()
        })
        .align_items(Alignment::Center)
        .background(menu.fill_top)
        .border_inside(1.0, menu.border_top)
        .rounded(RADIUS_CHIP)
        .child(words)
        .child(Rect::new(SPARE, 1.0));
    let hint = Overlay::new(hint)
        .placement(Placement::Top)
        .offset(0.0, GAP)
        .within_inset(page.clone(), GAP, GAP, GAP, GAP)
        .hit_test(HitTestBehavior::None);
    Some(beside.put(hint))
}
