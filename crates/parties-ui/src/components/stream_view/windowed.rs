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
    components::Row,
    core::{ElementRef, Signal},
    node::Element,
};

use super::{Place, holding::Holding, picture};
use crate::{
    components::{
        control::{Said, stop_around},
        surface::FILL,
        tokens,
    },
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
    pub(super) holding: Holding,
    /// The last control in the bar.
    pub(super) last: ElementRef,
    /// The end the keyboard came to while the bar was away; `None` once it
    /// is in the bar.
    enters: Signal<Option<End>>,
}

pub(super) struct StreamInWindow {
    /// The pointer is over the picture.
    pointer: Signal<bool>,
    /// The slider of the volume is held.
    slider: Signal<bool>,
    /// Tab brought the keyboard into the bar.
    keyboard: Signal<bool>,
    bar: InWindow,
}

impl Component for StreamInWindow {
    type Props = StreamInWindowProps;

    fn create(ctx: &mut Ctx) -> Self {
        let (slider, keyboard) = (ctx.signal(false), ctx.signal(false));
        let enters = ctx.signal(None);
        let holding = Holding::new(
            Arc::new({
                let (keyboard, enters) = (keyboard.clone(), enters.clone());
                move |here| {
                    set_if_changed(&keyboard, here);
                    set_if_changed(&enters, None);
                }
            }),
            Arc::new({
                let slider = slider.clone();
                move |held| set_if_changed(&slider, held)
            }),
        );
        Self {
            pointer: ctx.signal(false),
            slider,
            keyboard,
            bar: InWindow {
                holding,
                last: ElementRef::new(),
                enters,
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
        // A press beside the bar may leave the focus where it is and puts
        // its ring away: the keyboard is no longer in use then.
        let (brought, ringed) = (
            self.keyboard.get(),
            self.bar.holding.bar.focus_visible_within(),
        );
        let keyboard = brought && ringed;
        let enters = self.bar.enters.get();
        match enters {
            Some(End::First) => ctx.focus_handle().focus_visible(&self.bar.holding.bar),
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
    let stop = |end: End, id: &str, name: &str| {
        let (enters, holding) = (window.enters.clone(), window.holding.clone());
        stop_around()
            .id(id)
            .flex(1.0)
            .height(FILL)
            .called(name)
            .on_focus(move || {
                holding.entered();
                set_if_changed(&enters, Some(end));
            })
    };
    Row::new()
        .id("stream-bar-stand-ins")
        .width(FILL)
        .height(FILL)
        .pointer_events_none()
        .child(stop(
            End::First,
            "stream-stand-in-first",
            msg::control_back_to_room(),
        ))
        .child(stop(
            End::Last,
            "stream-stand-in-last",
            msg::control_fullscreen(),
        ))
}
