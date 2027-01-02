//! The one switch of the window: whether something is on.

use std::time::Duration;

use lurq::{
    components::{Rect, Row},
    layout::Alignment,
    node::transform::Transform2D,
};

use crate::theme::{Tokens, motion};

pub(crate) const SWITCH: (f32, f32) = (36.0, 20.0);
const SWITCH_INSET: f32 = 2.0;
const SWITCH_KNOB: f32 = SWITCH.1 - SWITCH_INSET * 2.0;
const SWITCH_TRAVEL: f32 = SWITCH.0 - SWITCH_INSET * 2.0 - SWITCH_KNOB;

/// A switch. It shows `on`; the row around it carries the click.
///
/// The knob slides from one end to the other and the track blends between
/// its two colours. The knob is laid out at the left end either way and
/// moved by a transform, which is what can slide: where a row puts its
/// child cannot.
pub(crate) fn switch(tokens: &Tokens, on: bool) -> Row {
    switch_that(tokens, on, true)
}

/// A [`switch`] that `blends`, or is at once as it is now.
pub(crate) fn switch_that(tokens: &Tokens, on: bool, blends: bool) -> Row {
    let (track, knob, shift) = if on {
        (tokens.accent, tokens.on_accent, SWITCH_TRAVEL)
    } else {
        (tokens.switch_track, tokens.switch_knob, 0.0)
    };
    let (mut fill, mut slide) = (motion::state_fill(), tokens.motion.slide());
    if !blends {
        fill = fill.duration(Duration::ZERO);
        slide = slide.duration(Duration::ZERO);
    }
    Row::new()
        .size(SWITCH.0, SWITCH.1)
        .padding(SWITCH_INSET)
        .align_items(Alignment::Center)
        .rounded(SWITCH.1 / 2.0)
        .background(track)
        .transition(fill.clone())
        .child(
            Rect::new(SWITCH_KNOB, SWITCH_KNOB)
                .rounded(SWITCH_KNOB / 2.0)
                .background(knob)
                .transform(Transform2D::translate(shift, 0.0))
                .transition(slide)
                .transition(fill),
        )
}
