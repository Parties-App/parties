//! A slider of a page: the one slider of the client, which stands at the places
//! the page gives it.

use std::sync::Arc;

use lurq::{
    app::{
        ctx::Ctx,
        events::{DragEvent, KeyboardEvent, MouseButton, MouseEvent},
    },
    components::{Rect, Row},
    core::Signal,
    layout::Alignment,
    node::Element as Built,
};
use parties_plugin_api::page::{Length, Slider};

use super::{
    controls::{ALONG, Way},
    look::Dressed,
    node::{Drawing, NodeView, id_of},
    place::Placed,
    scene::{Inside, Within},
    used::{LEAST_TOUCH, focused},
};
use crate::{
    components::{
        slider::{SLIDER, track},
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
    let slid = track(&of.paint, (&id, name), along, (0, ALONG));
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
            let cover = held_as_drawn(view, ctx, of, inside);
            (slid.pointer_events_none(), Some(cover))
        }
        _ => (slid, None),
    };
    Row::new()
        .align_items(Alignment::Center)
        .padding_custom(super::holders::padding(&of.node.style))
        .sized(sides.at_least(of.zoom.laid_out(SHORTEST), of.zoom.laid_out(high)))
        .dressed(&of.look)
        .child(slid.width(FILL))
        .with_children(cover)
        .into()
}

/// What lies over a slider in a scene and has the pointer in its place: the toolkit
/// goes by where the slider is laid out, and this by where it is drawn.
fn held_as_drawn(view: &NodeView, ctx: &Ctx, of: &Drawing<'_>, inside: &Inside) -> Built {
    let (board, key) = (of.board.clone(), Arc::clone(of.key));
    let (place, inside) = (view.place(), inside.clone());
    let goes = move |x: f32, y: f32| {
        let pose = (board.board().flights.of(&inside.thing.0))
            .map(|course| course.pose(board.board().turns.now()));
        let point = pose.and_then(|pose| inside.laid_out(pose, (x, y)));
        let way = place.width() - SLIDER;
        if let Some((x, _)) = point.filter(|_| way > 0.0) {
            let part = (x - place.x() - SLIDER / 2.0) / way;
            board.moved(&key, (part.clamp(0.0, 1.0) * ALONG as f32).round() as i32);
        }
    };
    let drags = goes.clone();
    let (holding, held) = (of.board.clone(), Arc::clone(of.key));
    let (letting, let_go) = (of.board.clone(), Arc::clone(of.key));
    let (focus, slider) = (ctx.focus_handle(), view.place());
    Rect::new(FILL, FILL)
        .absolute(0.0, 0.0, FILL, FILL)
        .finger_drags(true)
        .on_drag_start(move |event: DragEvent| {
            holding.holds(&held);
            focus.focus(&slider);
            goes(event.x, event.y);
        })
        .on_drag_move(move |event: DragEvent| drags(event.x, event.y))
        .on_drag_end(move |_: DragEvent| letting.lets_go(&let_go))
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
