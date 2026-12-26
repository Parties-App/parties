//! A stream in the window ([`StreamInWindow`]): who shares it and the bar of
//! controls are there while the pointer is over its picture.
//!
//! What lies on the picture counts as the picture. They also stay while the
//! slider of the volume is held, wherever the pointer went with it, and
//! while the keyboard is in the bar. Everything it takes to know that is of
//! this one stream.
//!
//! When the cells of the canvas are laid out anew, another one may come under
//! a pointer that rests: what lies on it waits until the pointer moves
//! ([`Resting`]).
//!
//! While the bar is away, two stops of Tab stand in for it
//! ([`stand_ins`]): the keyboard finds it where it would be, from both
//! sides, and brings it.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::{Row, Stack},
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
    model::{Cell, StreamName, StreamView, VoiceRoom},
    msg,
    view_model::{ShellModel, set_if_changed},
};

#[derive(Clone)]
pub(in crate::components) struct StreamInWindowProps {
    pub model: ShellModel,
    pub name: StreamName,
    /// The room the stream is shared into.
    pub room: VoiceRoom,
    pub cell: Cell,
    /// The cell is the whole canvas, however large that is laid out.
    pub fills_canvas: bool,
    /// The cell has room for the camera of who shares the stream.
    pub has_camera_room: bool,
    pub resting: Arc<Resting>,
}

impl PartialEq for StreamInWindowProps {
    fn eq(&self, other: &Self) -> bool {
        // One canvas has one of the last, for as long as it lives.
        (&self.model, self.name, &self.room, self.cell)
            == (&other.model, other.name, &other.room, other.cell)
            && self.fills_canvas == other.fills_canvas
            && self.has_camera_room == other.has_camera_room
    }
}

/// Whether the pointer rests on the canvas while the cells move under it.
/// The toolkit says that it entered the one that comes there, and that is no
/// reason to show anything: nobody pointed at it.
#[derive(Default)]
pub(in crate::components) struct Resting {
    waits: AtomicBool,
    /// Where the pointer last was over a cell. The toolkit reports a move
    /// also when nothing but what is under the pointer changed.
    last: Mutex<Option<(f32, f32)>>,
}

impl Resting {
    pub(in crate::components) fn wait_for_a_move(&self) {
        self.waits.store(true, Ordering::Release);
    }

    fn waits(&self) -> bool {
        self.waits.load(Ordering::Acquire)
    }

    /// The pointer is reported at `place`; returns whether it is one that
    /// moves.
    fn moved_to(&self, place: (f32, f32)) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.replace(place) != Some(place) {
            self.waits.store(false, Ordering::Release);
        }
        !self.waits()
    }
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

pub(in crate::components) struct StreamInWindow {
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
        let props = ctx.props::<StreamInWindowProps>().clone();
        let StreamInWindowProps { model, name, .. } = &props;
        let Cell {
            x,
            y,
            width,
            height,
        } = props.cell;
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
        let shared = props.room.stream(*name).zip(model.watched(*name));
        let Some((stream, view)) = shared else {
            // Between two updates of the state there is nothing to draw.
            return Stack::new();
        };
        let view = StreamView {
            camera: view.camera.filter(|_| props.has_camera_room),
            ..view
        };
        let mut members = props.room.members.iter();
        let owner = members.find(|member| member.user == name.0);
        let [over, moves, off] = std::array::from_fn(|_| self.pointer.clone());
        let [entered, moved] = std::array::from_fn(|_| Arc::clone(&props.resting));
        let place = Place::Window(&self.bar, *name);
        let picture = picture(
            &tokens,
            model,
            stream,
            owner,
            &view,
            (shown, place, (width, height)),
        );
        let picture = if props.fills_canvas {
            picture.absolute(0.0, 0.0, FILL, FILL)
        } else {
            picture.absolute(x, y, width, height)
        };
        picture
            .on_mouse_enter(move || {
                if !entered.waits() {
                    set_if_changed(&over, true);
                }
            })
            .on_mouse_move(move |event: MouseEvent| {
                if moved.moved_to((event.x, event.y)) {
                    set_if_changed(&moves, true);
                }
            })
            .on_mouse_leave(move || set_if_changed(&off, false))
    }
}

/// What stands where the bar would be while it is away: a stop of Tab for
/// each end of it, called as the control there is. The keyboard is on one
/// only until the render that follows, which draws the bar and puts the
/// keyboard into it. Neither shows, and neither takes the pointer.
pub(super) fn stand_ins(window: &InWindow, place: Place<'_>) -> Row {
    let stop = |end: End, id: &str, name: &str| {
        let (enters, holding) = (window.enters.clone(), window.holding.clone());
        stop_around()
            .id(place.id(id))
            .flex(1.0)
            .height(FILL)
            .called(name)
            .on_focus(move || {
                holding.entered();
                set_if_changed(&enters, Some(end));
            })
    };
    Row::new()
        .id(place.id("stream-bar-stand-ins"))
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
