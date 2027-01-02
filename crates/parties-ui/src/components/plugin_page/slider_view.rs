//! A slider of a page: the one slider of the client, which stands at the places
//! the page gives it.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        ctx::Ctx,
        events::{DragEvent, KeyboardEvent, MouseButton, MouseEvent, PointerKind},
    },
    components::{Rect, Row},
    core::Signal,
    layout::Alignment,
    node::Element as Built,
};
use parties_plugin_api::page::{Length, Slider};

use super::{
    board::locked,
    controls::{ALONG, Way},
    look::Dressed,
    node::{Drawing, NodeView, id_of},
    place::Placed,
    scene::{Inside, Within},
    used::{LEAST_TOUCH, focused},
};
use crate::{
    components::{
        slider::{SLIDER, bare_track},
        surface::FILL,
    },
    theme::motion::animated::Ring,
};

/// Width of one in what is only as wide as what is in it.
const WIDE: f32 = 220.0;
/// No slider is shorter, whatever the page says: its thumb has to have a way.
const SHORTEST: f32 = 48.0;

pub(super) fn slider(
    view: &NodeView,
    ctx: &Ctx,
    of: &Drawing<'_>,
    slider: &Slider,
    along: Signal<i32>,
) -> Built {
    let high = if of.board.touch() {
        LEAST_TOUCH
    } else {
        SLIDER
    };
    let mut sides = of.sides;
    if of.hugs[0] {
        sides = sides.otherwise_wide(WIDE);
    }
    if of.node.style.height == Length::Content {
        sides = sides.otherwise_high(high);
    }
    let (moving, moved) = (of.board.clone(), Arc::clone(of.key));
    let (holding, held) = (of.board.clone(), Arc::clone(of.key));
    let (stepping, stepped) = (of.board.clone(), Arc::clone(of.key));
    let (letting, let_go) = (of.board.clone(), Arc::clone(of.key));
    let (left, place) = (focused(view, of, false), view.place());
    let name = of.seen.name().unwrap_or_else(|| of.seen.text());
    // Every node begins with another word, so this is never one of them.
    let id = format!("in {}", id_of(of.key));
    let slid = bare_track(&of.paint, (&id, name), along.clone(), (0, ALONG));
    let slid = of.ringed(slid, of.paint.focus_ring, Ring::Apart);
    let slid = slid
        .ref_element(view.place())
        .height(high)
        .on_change(move |along, _| moving.moved(&moved, along.round() as i32))
        .on_mouse_down_passive(move |event: MouseEvent| {
            if event.button == MouseButton::Left {
                holding.holds(&held);
            }
        })
        .on_key_down(move |event: KeyboardEvent| {
            if let Some(way) = way_of(&event) {
                event.prevent_default();
                stepping.stepped(&stepped, way);
            }
        })
        .on_focus(focused(view, of, true))
        // The toolkit tells the end of a drag like this as well. The focus can go
        // in the middle of one: with Tab, or to where the page moved the slider.
        .on_blur(move || {
            if letting.board().focus.is_on(&let_go) && !place.focused() {
                left();
            } else {
                letting.lets_go(&let_go);
            }
        });
    let slid = if slider.enabled {
        slid
    } else {
        slid.describe("a11y_disabled", "true")
            .focusable(false)
            .pointer_events_none()
    };
    let (slid, cover) = match &of.within {
        Within::Thing(inside) if slider.enabled => {
            let cover = held_as_drawn(view, ctx, of, (inside, &along));
            (slid.pointer_events_none(), Some(cover))
        }
        _ => (slid, None),
    };
    Row::new()
        .align_items(Alignment::Center)
        .padding_custom(super::holders::padding(&of.node.style))
        .sized(sides.at_least(of.zoom.laid_out(SHORTEST), of.zoom.laid_out(high)))
        .dressed(of)
        .child(slid.width(FILL))
        .with_children(cover)
        .into()
}

/// How a slider in a scene is held.
#[derive(Default)]
pub(super) struct Grip {
    is_finger: AtomicBool,
    /// By so much of its way the pointer is beside the thumb.
    beside: Mutex<f32>,
}

/// What lies over a slider in a scene and has the pointer in its place: the toolkit
/// goes by where the slider is laid out, and this by where it is drawn. As outside, a
/// press of the mouse brings the thumb there, and with a finger it goes from where it
/// is, wherever that lands.
fn held_as_drawn(
    view: &NodeView,
    ctx: &Ctx,
    of: &Drawing<'_>,
    (inside, along): (&Inside, &Signal<i32>),
) -> Built {
    let (board, place, inside) = (of.board.clone(), view.place(), inside.clone());
    // How far along its way a point of the window is. Before the slider that is less
    // than nothing.
    let part_at = move |x: f32, y: f32| {
        let (x, _) = inside.under(&board, (x, y))?;
        let way = place.width() - SLIDER;
        (way > 0.0).then(|| (x - place.x() - SLIDER / 2.0) / way)
    };
    let (moving, moved) = (of.board.clone(), Arc::clone(of.key));
    let grip = Arc::clone(&view.grip);
    let goes = move |part: f32| {
        let part = part - *locked(&grip.beside);
        let along = (part.clamp(0.0, 1.0) * ALONG as f32).round();
        moving.moved(&moved, along as i32);
    };
    let (drags, drags_at) = (goes.clone(), part_at.clone());
    let (holding, held) = (of.board.clone(), Arc::clone(of.key));
    let (letting, let_go) = (of.board.clone(), Arc::clone(of.key));
    let (focus, slider, along) = (ctx.focus_handle(), view.place(), along.clone());
    let takes_keyboard = move || focus.focus(&slider);
    let touched = takes_keyboard.clone();
    let (pressed, gripped) = (Arc::clone(&view.grip), Arc::clone(&view.grip));
    Rect::new(FILL, FILL)
        .absolute(0.0, 0.0, FILL, FILL)
        .finger_drags(true)
        .on_mouse_down_passive(move |event: MouseEvent| {
            let is_finger = event.pointer_kind == PointerKind::Touch;
            pressed.is_finger.store(is_finger, Ordering::Relaxed);
        })
        .on_drag_start(move |event: DragEvent| {
            holding.holds(&held);
            takes_keyboard();
            let Some(part) = part_at(event.x, event.y) else {
                return;
            };
            if gripped.is_finger.load(Ordering::Relaxed) {
                let thumb = along.get_untracked() as f32 / ALONG as f32;
                *locked(&gripped.beside) = part - thumb;
            } else {
                *locked(&gripped.beside) = 0.0;
                goes(part);
            }
        })
        .on_drag_move(move |event: DragEvent| {
            if let Some(part) = drags_at(event.x, event.y) {
                drags(part);
            }
        })
        .on_drag_end(move |_: DragEvent| letting.lets_go(&let_go))
        // A finger that only touches it drags nothing.
        .on_click(move |_: MouseEvent| touched())
        .into()
}

/// What a key does with the slider that has the keyboard, as with those of the
/// client.
fn way_of(event: &KeyboardEvent) -> Option<Way> {
    if !event.focus_within || event.ctrl || event.alt || event.meta {
        return None;
    }
    match event.key.as_str() {
        "ArrowRight" | "ArrowUp" => Some(Way::Steps(1)),
        "ArrowLeft" | "ArrowDown" => Some(Way::Steps(-1)),
        "PageUp" => Some(Way::Pages(1)),
        "PageDown" => Some(Way::Pages(-1)),
        "Home" => Some(Way::Least),
        "End" => Some(Way::Most),
        _ => None,
    }
}
