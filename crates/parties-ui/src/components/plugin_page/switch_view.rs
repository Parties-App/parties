//! A switch of a page, with what it turns on in front of it.

use std::sync::Arc;

use lurq::{
    app::events::MouseEvent,
    core::Signal,
    layout::{Alignment, layout_kind::Justify},
    node::{CursorIcon, Element as Built},
};
use parties_plugin_api::page::Toggle;

use super::{
    holders::padding,
    look::Dressed,
    node::{Drawing, NodeView},
    place::Placed,
    used::focused,
};
use crate::{
    components::{
        control::{Off, Said, edgeless_stop},
        switch::switch_that,
    },
    theme::{Animated, TextRole, motion::animated::Ring, tokens::RADIUS_CHIP},
};

/// Between the words and the switch.
const GAP: f32 = 12.0;

pub(super) fn switch(
    view: &NodeView,
    of: &Drawing<'_>,
    toggle: &Toggle,
    is_on: &Signal<bool>,
) -> Built {
    let style = &of.node.style;
    let label = of.seen.text();
    let is_on = is_on.get();
    let least = of.least();
    let place = of.ringed(edgeless_stop(&of.paint), of.paint.focus_ring, Ring::Apart);
    let place = place
        .switched(is_on)
        .called(of.seen.name().unwrap_or(label))
        .ref_element(view.place())
        .spacing(if style.gap > 0.0 { style.gap } else { GAP })
        .align_items(Alignment::Center)
        // In a place that is wider it stands at the end, as in the settings.
        .justify(Justify::SpaceBetween)
        .rounded(RADIUS_CHIP)
        .padding_custom(padding(style))
        .sized(of.sides.at_least(least, least))
        .dressed(&of.look)
        .on_focus(focused(view, of, true))
        .on_blur(focused(view, of, false));
    let place = if toggle.enabled {
        let (board, key) = (of.board.clone(), Arc::clone(of.key));
        place
            .cursor(CursorIcon::Pointer)
            .pressable()
            .on_click(move |event: MouseEvent| {
                event.stop_propagation();
                board.turned(&key);
            })
    } else {
        // How pale it is comes with its colours.
        place.off()
    };
    let ink = of.paint.ink(style, of.paint.text);
    let knob = switch_that(&of.paint, is_on, of.is_by_person);
    let place = if label.is_empty() {
        place
    } else {
        place.child(of.letters.line(TextRole::Label, ink, label))
    };
    place.child(knob.flex_shrink(0.0)).into()
}
