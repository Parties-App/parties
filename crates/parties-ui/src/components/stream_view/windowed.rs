//! A stream in the window ([`StreamInWindow`]): who shares it and the bar of
//! controls are there while the pointer is over its picture.
//!
//! What lies on the picture counts as the picture. They also stay while the
//! slider of the volume is held, wherever the pointer went with it, and
//! while the keyboard is in the bar. Everything it takes to know that is of
//! this one stream.
//!
//! While the bar is away, two stops of Tab stand in for it
//! ([`stand_ins`]): the keyboard finds it where it would be, from both
//! sides, and brings it.

use std::sync::Arc;

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Row, Stack},
    core::{ElementRef, Signal},
    node::Element,
};

use super::{Place, picture};
use crate::{
    components::{control::Said, surface::FILL, tokens},
    model::{RoomMember, RoomStream, StreamView},
    msg,
    view_model::{ShellModel, set_if_changed},
};

#[derive(Clone, PartialEq)]
pub(super) struct StreamInWindowProps {
    pub(super) model: ShellModel,
    pub(super) stream: RoomStream,
    pub(super) owner: Option<RoomMember>,
    pub(super) view: StreamView,
    /// The size of the picture.
    pub(super) size: (f32, f32),
}

/// An end of the bar of controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    First,
    Last,
}

/// What a stream in the window has to do with its bar of controls.
pub(super) struct InWindow {
    /// The bar, and the last control in it.
    bar: ElementRef,
    pub(super) last: ElementRef,
    /// The slider of the volume was taken hold of (`true`) or let go.
    pub(super) slider_held: Arc<dyn Fn(bool) + Send + Sync>,
    /// The end the keyboard came to while the bar was away; `None` once it
    /// is in the bar.
    enters: Signal<Option<End>>,
}

impl InWindow {
    /// `bar` as the bar of controls the keyboard is followed in.
    pub(super) fn follow(&self, bar: Row) -> Row {
        let enters = self.enters.clone();
        bar.ref_element(self.bar.clone())
            .on_focus(move || set_if_changed(&enters, None))
    }
}

pub(super) struct StreamInWindow {
    /// The pointer is over the picture.
    pointer: Signal<bool>,
    /// The slider of the volume is held.
    slider: Signal<bool>,
    bar: InWindow,
}

impl Component for StreamInWindow {
    type Props = StreamInWindowProps;

    fn create(ctx: &mut Ctx) -> Self {
        let slider = ctx.signal(false);
        let held = slider.clone();
        Self {
            pointer: ctx.signal(false),
            slider,
            bar: InWindow {
                bar: ElementRef::new(),
                last: ElementRef::new(),
                slider_held: Arc::new(move |now| set_if_changed(&held, now)),
                enters: ctx.signal(None),
            },
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let StreamInWindowProps {
            model,
            stream,
            owner,
            view,
            size,
        } = ctx.props::<StreamInWindowProps>().clone();
        // Each is read whatever the others say, for each to bring a render.
        let (pointer, slider) = (self.pointer.get(), self.slider.get());
        // The keyboard, and not the focus alone: a press takes the focus to
        // the slider as well, and would keep the bar for good.
        let keyboard = self.bar.bar.focus_visible_within();
        let enters = self.bar.enters.get();
        match enters {
            Some(End::First) => ctx.focus_handle().focus_visible(&self.bar.bar),
            Some(End::Last) => ctx.focus_handle().focus_visible(&self.bar.last),
            None => {}
        }
        let shown = pointer || slider || keyboard || enters.is_some();
        let (over, off) = (self.pointer.clone(), self.pointer.clone());
        picture(
            &tokens,
            &model,
            &stream,
            owner.as_ref(),
            &view,
            (shown, Place::Window(&self.bar), size),
        )
        .width(FILL)
        .flex(1.0)
        .on_mouse_enter(move || set_if_changed(&over, true))
        .on_mouse_leave(move || set_if_changed(&off, false))
    }
}

/// What stands where the bar would be while it is away: a stop of Tab for
/// each end of it, called as the control there is. The keyboard is on one
/// only until the render that follows, which draws the bar and puts the
/// keyboard into it. Neither shows, and neither takes the pointer.
pub(super) fn stand_ins(window: &InWindow) -> Row {
    let stop = |end: End, name: &str| {
        let enters = window.enters.clone();
        Stack::new()
            .flex(1.0)
            .height(FILL)
            .tab_index(0)
            .focusable(true)
            .called(name)
            .on_focus(move || set_if_changed(&enters, Some(end)))
    };
    Row::new()
        .key("stream-bar-stand-ins")
        .width(FILL)
        .height(FILL)
        .pointer_events_none()
        .child(stop(End::First, msg::control_back_to_room()))
        .child(stop(End::Last, msg::control_fullscreen()))
}
