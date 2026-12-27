//! A stream in the window ([`StreamInWindow`]): who shares it and the bar of
//! controls are there while the pointer is over its picture.
//!
//! What lies on the picture counts as the picture. They also stay while the
//! slider of the volume is held, wherever the pointer went with it, and
//! while the keyboard is in the bar. Everything it takes to know that is of
//! this one stream.
//!
//! What comes under a pointer that rests is nothing it went to
//! ([`ShellModel::waits_for_a_move`]): the bar is away until the pointer moves,
//! when the canvas laid its cells out anew and when a button of the bar begins
//! by itself to do something else.
//!
//! While the bar is away, two stops of Tab stand in for it
//! ([`stand_ins`]): the keyboard finds it where it would be, from both
//! sides, and brings it.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
        events::MouseEvent,
    },
    components::{Row, Stack},
    core::{ElementRef, Signal},
    node::Element,
};

use super::{Place, control_bar::back_name, holding::Holding, holds_bar, picture};
use crate::{
    components::{
        control::{Said, stop_around},
        surface::FILL,
        tokens,
    },
    model::{Cell, StreamName, StreamView, VoiceRoom},
    msg,
    view_model::{
        ShellModel, set_if_changed,
        watched::{Opened, STAYS_OPEN},
    },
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
    /// Where the picture is, for whoever follows it on the canvas.
    pub place: ElementRef,
    /// Leads the keyboard into the bar, whether or not that is there.
    pub enters: Enters,
}

impl PartialEq for StreamInWindowProps {
    fn eq(&self, other: &Self) -> bool {
        // The last two stay the same for as long as the cell lives.
        (&self.model, self.name, &self.room, self.cell)
            == (&other.model, other.name, &other.room, other.cell)
            && self.fills_canvas == other.fills_canvas
            && self.has_camera_room == other.has_camera_room
    }
}

/// An end of the bar of controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::components) enum End {
    First,
    Last,
}

/// The end the keyboard comes to while the bar is away or about to go; `None`
/// once it is in the bar.
pub(in crate::components) type Enters = Signal<Option<End>>;

/// What a stream in the window has to do with its bar of controls.
pub(super) struct InWindow {
    pub(super) holding: Holding,
    /// The last control in the bar.
    pub(super) last: ElementRef,
    enters: Enters,
}

/// What the buttons of the bar do.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Offers {
    /// What nobody here changes: what the way back is called, whether there is
    /// a button for a camera, and whether the stream has sound.
    given: (&'static str, bool, bool),
    /// What the buttons themselves change: whether the stream is muted, and
    /// whether its diagnostics and the camera are shown.
    switched: (bool, bool, bool),
}

impl Offers {
    fn of(model: &ShellModel, view: &StreamView) -> Self {
        let shown = view.camera.is_some_and(|inset| !inset.hidden);
        Self {
            given: (back_name(model), view.camera.is_some(), view.has_sound),
            switched: (view.muted, view.diagnostics_open, shown),
        }
    }
}

pub(in crate::components) struct StreamInWindow {
    /// The pointer is over the picture.
    pointer: Signal<bool>,
    /// The slider of the volume is held.
    slider: Signal<bool>,
    /// Tab brought the keyboard into the bar.
    keyboard: Signal<bool>,
    bar: InWindow,
    offered: Mutex<Option<Offers>>,
    /// A finger that is about to lift brings the bar.
    opens: Arc<AtomicBool>,
    /// Closes the picture that a tap opened.
    closes: Timeout,
}

impl Component for StreamInWindow {
    type Props = StreamInWindowProps;

    fn create(ctx: &mut Ctx) -> Self {
        let (slider, keyboard) = (ctx.signal(false), ctx.signal(false));
        let props = ctx.props::<StreamInWindowProps>();
        let StreamInWindowProps { model, name, .. } = props;
        let enters = props.enters.clone();
        let (model, own) = (model.clone(), Opened::Picture(*name));
        let closes = ctx.create_timeout(STAYS_OPEN, move || model.close_opened(|open| open == own));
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
            offered: Mutex::default(),
            opens: Arc::default(),
            closes,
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
        let mut enters = self.bar.enters.get();
        if enters.is_some() {
            self.bar.holding.entered();
        }
        if enters.is_some() && !holds_bar((width, height)) {
            // There is no bar to come to: on to what follows.
            self.bar.enters.set(None);
            ctx.focus_handle().focus_onward();
            enters = None;
        }
        match enters {
            Some(End::First) => ctx.focus_handle().focus_visible(&self.bar.holding.bar),
            Some(End::Last) => ctx.focus_handle().focus_visible(&self.bar.last),
            None => {}
        }
        let shared = props.room.stream(*name).zip(model.watched(*name));
        let Some((stream, view)) = shared else {
            // Between two updates of the state there is nothing to draw.
            return Stack::new();
        };
        let view = StreamView {
            camera: view.camera.filter(|_| props.has_camera_room),
            ..view
        };
        let own = Opened::Picture(*name);
        if self.others_are_offered(model, Offers::of(model, &view)) {
            if pointer {
                model.wait_for_a_move();
            }
            model.close_opened(|open| open == own);
        }
        let (pointed_at, opened) = (!model.waits_for_a_move() && pointer, model.opened());
        let shown = pointed_at || opened == Some(own) || slider || keyboard || enters.is_some();
        let mut members = props.room.members.iter();
        let owner = members.find(|member| member.user == name.0);
        let [over, moves, off, on] = std::array::from_fn(|_| self.pointer.clone());
        let [entered, moved, tapped, opened] = std::array::from_fn(|_| model.clone());
        let (drawn_at, closes) = (props.place.clone(), self.closes.clone());
        let (taps, opens) = (Arc::clone(&self.opens), Arc::clone(&self.opens));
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
            .ref_element(props.place.clone())
            .on_mouse_enter(move || set_if_changed(&over, entered.pointer_hovers()))
            .on_mouse_move(move |event: MouseEvent| {
                set_if_changed(&moves, moved.pointer_moved(&event));
            })
            .on_mouse_up(move |event: MouseEvent| {
                let by_tap = tapped.tap_opens(&event, on.get_untracked());
                taps.store(by_tap, Ordering::Relaxed);
            })
            .on_mouse_leave(move || {
                set_if_changed(&off, false);
                // A bar that came before the click of this very tap would
                // take it.
                if opens.swap(false, Ordering::Relaxed) {
                    opened.open(own, &drawn_at);
                    closes.restart();
                }
            })
    }
}

impl StreamInWindow {
    /// The bar has `offers` from now on; returns whether it had others, and no
    /// press of the pointer there made them these.
    fn others_are_offered(&self, model: &ShellModel, offers: Offers) -> bool {
        let mut offered = self.offered.lock().unwrap_or_else(PoisonError::into_inner);
        offered.replace(offers).is_some_and(|before| {
            before.given != offers.given
                || before.switched != offers.switched && !model.pointer_changed_it()
        })
    }
}

/// What stands where the bar would be while it is away: a stop of Tab for
/// each end of it, called as the control there is. The keyboard is on one
/// only until the render that follows, which draws the bar and puts the
/// keyboard into it. Neither shows, and neither takes the pointer.
pub(super) fn stand_ins(model: &ShellModel, window: &InWindow, place: Place<'_>) -> Row {
    let stop = |end: End, id: &str, name: &str| {
        let enters = window.enters.clone();
        stop_around()
            .id(place.id(id))
            .flex(1.0)
            .height(FILL)
            .called(name)
            .on_focus(move || set_if_changed(&enters, Some(end)))
    };
    Row::new()
        .id(place.id("stream-bar-stand-ins"))
        .width(FILL)
        .height(FILL)
        .pointer_events_none()
        .child(stop(End::First, "stream-stand-in-first", back_name(model)))
        .child(stop(
            End::Last,
            "stream-stand-in-last",
            msg::control_fullscreen(),
        ))
}
