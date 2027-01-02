//! What a person presses: buttons and links.
//!
//! Both are the client's own [`control`], so they answer the pointer and the
//! keyboard as everything else in the window does. Both say no more than that
//! they were pressed: where a link leads is asked and opened by whoever shows
//! the page.

use std::{sync::Arc, time::Duration};

use lurq::{
    app::events::MouseEvent,
    components::Button as Pressed,
    layout::{Alignment, layout_kind::Justify, text_style::TextUnderline},
    node::{CursorIcon, Element as Built, color::Color},
};
use parties_plugin_api::page::{Button, Length, Link, Weight};

use super::{
    hint::with_hint,
    holders::padding,
    look::{Dressed, Paint, role},
    node::{Drawing, ICON, NodeView, covering},
    pictures::Pixels,
    place::Placed,
    symbols::symbol,
};
use crate::{
    components::{
        control::{INERT, Off, Said, control_around, stop_around},
        icon::{Icon, icon},
        surface::FILL,
    },
    theme::{
        Animated, Surface, TextRole, Tokens,
        motion::{self, animated::Ring, clear},
        tokens::{RADIUS_CHIP, RADIUS_CONTROL},
    },
};

/// Height of a button whose node says none.
const BUTTON: f32 = 34.0;
const BUTTON_PADDING: f32 = 14.0;
const BUTTON_GAP: f32 = 8.0;
/// Least side of what a pointer presses. A link has it as its height.
pub(super) const LEAST: f32 = 28.0;
/// The same for a finger.
pub(super) const LEAST_TOUCH: f32 = 44.0;
/// How much is seen of the words of a primary button that is off, where [`INERT`]
/// of its fill is. They lie on that, and as pale as it they could not be read.
const WORDS_OFF: f32 = 0.7;
const LINK_GAP: f32 = 6.0;
const LINK_ICON: f32 = 14.0;
const LINK_ICON_TOUCH: f32 = 16.0;

pub(super) const fn least(is_touch: bool) -> f32 {
    if is_touch { LEAST_TOUCH } else { LEAST }
}

pub(super) fn button(view: &NodeView, of: &Drawing<'_>, button: &Button) -> Built {
    let is_touch = of.board.touch();
    let sign = button.icon.as_deref().and_then(symbol);
    let face = button.face.as_ref();
    let is_bare = button.bare && face.is_none() && sign.is_some();
    let label = of.seen.text();

    let (place, own_ink) = weighed(view, of, button);
    let ring = match button.weight {
        Weight::Primary => of.paint.on_accent,
        Weight::Normal | Weight::Quiet | Weight::Danger => of.paint.focus_ring,
    };
    let mut place = of.ringed(place, ring, Ring::Within);
    // What the page gives stands in the place of what the client has.
    if of.node.style.radius <= 0.0 {
        place = place.rounded(RADIUS_CONTROL);
    }
    let has_padding = of.node.style.padding != Default::default();
    place = if face.is_some() {
        // The picture goes up to the edge.
        place
    } else if has_padding {
        place.padding_custom(padding(&of.node.style))
    } else if is_bare {
        place
    } else {
        place.padding_horizontal(BUTTON_PADDING)
    };
    let mut sides = of.sides;
    let own_height = if is_touch { LEAST_TOUCH } else { BUTTON };
    if of.node.style.height == Length::Content {
        sides = sides.otherwise_high(own_height);
    }
    if is_bare {
        sides = sides.otherwise_wide(own_height);
    }
    let gap = of.node.style.gap;
    place = place
        .spacing(if gap > 0.0 { gap } else { BUTTON_GAP })
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .sized(sides.at_least(of.least(), of.least()))
        .called(of.seen.name().unwrap_or(label))
        .ref_element(view.place())
        .on_focus(focused(view, of, true))
        .on_blur(focused(view, of, false));

    let ink = if button.weight == Weight::Primary && !button.enabled {
        let words = Paint::of(of.paint.full, of.paint.seen * WORDS_OFF / INERT);
        words.ink(&of.node.style, words.text)
    } else {
        of.paint.ink(&of.node.style, own_ink)
    };
    place = place.dressed(of);
    if let Some(face) = face {
        let radius = of.node.style.radius;
        let radius = if radius > 0.0 { radius } else { RADIUS_CONTROL };
        place = match view.pixels(of, face) {
            Pixels::Nothing => place,
            // Its own fill would shine through a second one.
            Pixels::Later => place.background(of.paint.block.fill),
            Pixels::Here(pixels) => {
                // It says nothing of how large the button is.
                place.child(covering(of, pixels, radius).absolute(0.0, 0.0, FILL, FILL))
            }
        };
    } else {
        place = place.with_children(sign.map(|sign| icon(sign, ICON, ink)));
        if !is_bare {
            let role = label_role(is_touch, button.weight);
            place = place.child(of.letters.line(role, ink, label));
        }
    }
    place = if button.enabled {
        place.on_click(presses(of))
    } else {
        // How pale it is comes with its colours.
        place.off()
    };
    if is_bare {
        place = with_hint(place, view, of);
    }
    place.into()
}

/// On a phone all buttons are wide, and there the labels of such are strong.
const fn label_role(is_touch: bool, weight: Weight) -> TextRole {
    match weight {
        Weight::Primary => TextRole::LabelStrong,
        _ if is_touch => TextRole::LabelStrong,
        Weight::Normal | Weight::Quiet | Weight::Danger => TextRole::Label,
    }
}

/// The client's look of a button of this weight, and the colour of its words.
fn weighed(view: &NodeView, of: &Drawing<'_>, button: &Button) -> (Pressed, Color) {
    let tokens: &Tokens = &of.paint;
    let on = |surface: Surface, hover: Color| {
        let place = control_around()
            .background(surface.fill)
            .border_inside(1.0, surface.border)
            .rounded(surface.radius);
        hovered(place, view, of, button, hover)
    };
    match button.weight {
        Weight::Primary => (control_around().background(tokens.accent), tokens.on_accent),
        Weight::Normal => (on(tokens.control, tokens.control_hover.fill), tokens.text),
        Weight::Quiet => {
            let fill = tokens.control_hover.fill;
            let place = control_around().background(clear(fill));
            (
                hovered(place, view, of, button, fill),
                tokens.text_secondary,
            )
        }
        Weight::Danger => {
            let hover = tokens.control_danger.border;
            (on(tokens.control_danger, hover), tokens.danger_label)
        }
    }
}

/// Only what can be pressed answers the pointer. It blends as all in the window
/// does, unless it is the page that changes it.
fn hovered(
    place: Pressed,
    view: &NodeView,
    of: &Drawing<'_>,
    button: &Button,
    fill: Color,
) -> Pressed {
    if !button.enabled {
        return place;
    }
    let under = view.under();
    let left = under.clone();
    let blend = if of.is_by_person {
        motion::fill()
    } else {
        motion::fill().duration(Duration::ZERO)
    };
    place
        .hovered(move |style| style.background(fill))
        .transition(blend)
        .on_mouse_enter(move || under.set(true))
        .on_mouse_leave(move || left.set(false))
}

pub(super) fn link(view: &NodeView, of: &Drawing<'_>, link: &Link) -> Built {
    let is_touch = of.board.touch();
    let ink = of.paint.ink(&of.node.style, of.paint.accent_text);
    let is_lit = view.lit.get();
    let line = if is_lit { ink } else { clear(ink) };
    let words = of.letters.line(role(link.role), ink, of.seen.text());
    let words = words.underline(TextUnderline::new().color(line));
    let glyph = if is_touch { LINK_ICON_TOUCH } else { LINK_ICON };
    let lights = |is_lit: bool| {
        let lit = view.lit.clone();
        move || lit.set(is_lit)
    };
    // Its words stand where the page puts it, and nothing around them takes
    // room: so the ring is around it and not in it, as with a line of text.
    let place = of.ringed(stop_around(), of.paint.focus_ring, Ring::Apart);
    let place = place
        .cursor(CursorIcon::Pointer)
        .pressable()
        .spacing(LINK_GAP)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .sized(of.sides.at_least(0.0, of.least()))
        .dressed(of)
        .called(of.seen.name().unwrap_or_else(|| of.seen.text()))
        .on_mouse_enter(lights(true))
        .on_mouse_leave(lights(false))
        .ref_element(view.place())
        .on_focus(focused(view, of, true))
        .on_blur(focused(view, of, false))
        .on_click(presses(of));
    place
        .child(words)
        .child(icon(Icon::ArrowOut, glyph, ink))
        .into()
}

/// Tells the page and what is drawn that the focus came to the node, or left it.
pub(super) fn focused(
    view: &NodeView,
    of: &Drawing<'_>,
    is_focused: bool,
) -> impl Fn() + Send + Sync + 'static {
    let (board, key) = (of.board.clone(), Arc::clone(of.key));
    let lit = view.lit.clone();
    move || {
        lit.set(is_focused);
        let focus = &board.board().focus;
        if is_focused {
            focus.came(&key);
        } else {
            focus.left(&key);
        }
    }
}

fn presses(of: &Drawing<'_>) -> impl Fn(MouseEvent) + Send + Sync + 'static {
    let (board, key) = (of.board.clone(), Arc::clone(of.key));
    move |event| {
        event.stop_propagation();
        board.pressed(&key);
    }
}
