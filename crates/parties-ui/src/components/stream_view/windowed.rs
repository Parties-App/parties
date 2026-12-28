//! A stream in the window ([`StreamInWindow`]): who shares it and the bar of
//! controls are there while the pointer is over its picture.
//!
//! What lies on the picture counts as the picture. They also stay while the
//! slider of the volume is held, wherever the pointer went with it, and
//! while the keyboard is in the bar or on the picture, which has the ring then.
//! Everything it takes to know that is of this one stream.
//!
//! What comes under a pointer that rests is nothing it went to
//! ([`ShellModel::waits_for_a_move`]): the bar is away until the pointer moves,
//! when the canvas laid its cells out anew and when a button of the bar begins
//! by itself to do something else. The diagnostics card is where it was then, and
//! can be closed; one that comes under the pointer waits like anything else.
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

use super::{
    BarControl, ControlPlaces, Drawn, Place, Stops, cell_id,
    control_bar::back_name,
    controls::{controls, stops_in},
    holding::Holding,
    on_picture::OnPicture,
    picture,
};
use crate::{
    components::{
        control::{Said, stop_around},
        surface::FILL,
        tokens,
    },
    model::{Cell, StreamName, StreamView, VoiceRoom},
    msg,
    theme::{Animated, tokens::RADIUS_BLOCK},
    view_model::{
        ShellModel, set_if_changed,
        watched::{Opened, STAYS_OPEN, keyboard::PassedTo},
    },
};

/// How far the ring of the keyboard is from the edge of the picture.
const RING_INSET: f32 = 2.0;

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
    /// The stop of the keyboard on the picture, which there is beside others.
    pub stop: ElementRef,
    /// Leads the keyboard into the bar, whether or not that is there.
    pub enters: Enters,
    /// Where the controls of the bar are.
    pub controls: ControlPlaces,
    /// The picture the keyboard is on, or was last: Tab goes through the bar
    /// of that one.
    pub kept: Signal<Option<StreamName>>,
    /// That is this one.
    pub has_stops: bool,
}

impl PartialEq for StreamInWindowProps {
    fn eq(&self, other: &Self) -> bool {
        // The others stay the same for as long as the cell lives.
        (&self.model, self.name, &self.room, self.cell)
            == (&other.model, other.name, &other.room, other.cell)
            && self.fills_canvas == other.fills_canvas
            && self.has_camera_room == other.has_camera_room
            && self.has_stops == other.has_stops
    }
}

impl StreamInWindowProps {
    /// What the cell has room for.
    fn on_picture(&self) -> OnPicture {
        let area = (self.cell.width, self.cell.height);
        if self.fills_canvas {
            OnPicture::alone(area)
        } else {
            OnPicture::beside_others(area)
        }
    }

    fn stops(&self) -> Stops {
        match (self.fills_canvas, self.has_stops) {
            (true, _) => Stops::All,
            (false, true) => Stops::Bar,
            (false, false) => Stops::Nothing,
        }
    }
}

/// Where the keyboard comes into the bar of controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::components) enum End {
    First,
    Last,
    /// At this one, or where it is not there any more, at the stop on the
    /// picture; a stream that is alone has none, and is entered at the first.
    At(BarControl),
}

/// Where the keyboard comes to while the bar is away or about to go; `None`
/// once it is in the bar.
pub(in crate::components) type Enters = Signal<Option<End>>;

/// What a stream in the window has to do with its bar of controls.
pub(super) struct InWindow {
    pub(super) holding: Holding,
    pub(super) controls: ControlPlaces,
    /// The diagnostics card.
    pub(super) card: ElementRef,
    /// The line that says why there is no picture.
    pub(super) line: ElementRef,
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
    model: ShellModel,
    name: StreamName,
    /// The pointer is over the picture.
    pointer: Signal<bool>,
    /// The slider of the volume is held.
    slider: Signal<bool>,
    /// Tab brought the keyboard into the bar.
    keyboard: Signal<bool>,
    bar: InWindow,
    offered: Mutex<Option<Offers>>,
    /// The controls the keyboard could be on when it was drawn last.
    stops: Mutex<Vec<BarControl>>,
    /// The size of the line that says why there is no picture, as it was laid
    /// out last. One that gave way to the bar has the size it had: the card
    /// beside it would come and go with the pointer.
    line_size: Signal<Option<(f32, f32)>>,
    /// The diagnostics card is there, and it came with the last render.
    has_card: AtomicBool,
    card_came: AtomicBool,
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
        let (enters, kept) = (props.enters.clone(), props.kept.clone());
        let controls = props.controls.clone();
        let (model, name, own) = (model.clone(), *name, Opened::Picture(*name));
        let opened = model.clone();
        let closes =
            ctx.create_timeout(STAYS_OPEN, move || opened.close_opened(|open| open == own));
        let holding = Holding::new(
            Arc::new({
                let (keyboard, enters) = (keyboard.clone(), enters.clone());
                let kept = kept.clone();
                move |here| {
                    set_if_changed(&keyboard, here);
                    set_if_changed(&enters, None);
                    if here {
                        set_if_changed(&kept, Some(name));
                    }
                }
            }),
            Arc::new({
                let slider = slider.clone();
                move |held| {
                    set_if_changed(&slider, held);
                    if held {
                        // The press leaves the keyboard there.
                        set_if_changed(&kept, Some(name));
                    }
                }
            }),
        );
        Self {
            model,
            name,
            pointer: ctx.signal(false),
            slider,
            keyboard,
            bar: InWindow {
                holding,
                controls,
                card: ElementRef::new(),
                line: ElementRef::new(),
                enters,
            },
            offered: Mutex::default(),
            stops: Mutex::default(),
            line_size: ctx.signal(None),
            has_card: AtomicBool::new(false),
            card_came: AtomicBool::new(false),
            opens: Arc::default(),
            closes,
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let props = ctx.props::<StreamInWindowProps>().clone();
        let StreamInWindowProps { model, name, .. } = &props;
        let on = props.on_picture();
        // Each is read whatever the others say, for each to bring a render.
        let (pointer, slider) = (self.pointer.get(), self.slider.get());
        // A press beside the bar may leave the focus where it is and puts
        // its ring away: the keyboard is no longer in use then.
        let (brought, ringed) = (
            self.keyboard.get(),
            self.bar.holding.bar.focus_visible_within(),
        );
        let keyboard = brought && ringed;
        let on_picture = !props.fills_canvas && props.stop.focus_visible();
        let shared = props.room.stream(*name).zip(model.watched(*name));
        let Some((stream, view)) = shared else {
            // Between two updates of the state there is nothing to draw.
            return Stack::new();
        };
        let view = StreamView {
            camera: view.camera.filter(|_| props.has_camera_room),
            ..view
        };
        let enters =
            self.keyboard_enters(ctx, &props, stops_in(&controls(&view, on, false), &view));
        let own = Opened::Picture(*name);
        if self.others_are_offered(model, Offers::of(model, &view)) {
            if pointer {
                model.bar_waits_for_a_move();
            }
            model.close_opened(|open| open == own);
        }
        let (pointed_at, opened) = (!model.waits_for_a_move() && pointer, model.opened());
        let by_keys = keyboard || on_picture || enters.is_some();
        let shown = pointed_at || opened == Some(own) || slider || by_keys;
        let mut members = props.room.members.iter();
        let owner = members.find(|member| member.user == name.0);
        let [over, moves, off, rests] = std::array::from_fn(|_| self.pointer.clone());
        let [entered, moved, tapped, opened] = std::array::from_fn(|_| model.clone());
        let (drawn_at, closes) = (props.place.clone(), self.closes.clone());
        let (taps, opens, of) = (Arc::clone(&self.opens), Arc::clone(&self.opens), *name);
        let line = (!view.problem.is_empty()).then(|| {
            // Nothing is beside a line nobody knows the size of yet.
            let size = self.line_size.get();
            size.unwrap_or((f32::INFINITY, f32::INFINITY))
        });
        let card = on.card(line).filter(|_| view.diagnostics_open);
        let has_card = card.is_some() && model.diagnostics().card(*name).is_some();
        let had_card = self.has_card.swap(has_card, Ordering::Relaxed);
        if has_card && !had_card {
            self.card_came.store(true, Ordering::Relaxed);
        }
        let drawn = Drawn {
            place: Place::Window(&self.bar, *name),
            on,
            overlays: shown,
            card,
            stops: props.stops(),
        };
        // Over all that lies on the picture. Its corners are those of the
        // cell, less the distance to them.
        let ring = Stack::new()
            .key("stream-ring")
            .id(cell_id("stream-ring", *name))
            .absolute(
                RING_INSET,
                RING_INSET,
                props.cell.width - 2.0 * RING_INSET,
                props.cell.height - 2.0 * RING_INSET,
            )
            .rounded(RADIUS_BLOCK)
            .pointer_events_none()
            .ringed_while(on_picture, tokens.focus_ring);
        picture(&tokens, model, stream, owner, &view, drawn)
            .width(FILL)
            .height(FILL)
            .child(ring)
            .ref_element(props.place.clone())
            .on_mouse_enter(move || set_if_changed(&over, entered.pointer_hovers()))
            .on_mouse_move(move |event: MouseEvent| {
                set_if_changed(&moves, moved.pointer_moved(&event));
            })
            .on_mouse_up(move |event: MouseEvent| {
                let by_tap = tapped.tap_opens(&event, rests.get_untracked());
                taps.store(by_tap, Ordering::Relaxed);
            })
            .on_mouse_leave(move || {
                set_if_changed(&off, false);
                // A bar that came before the click of this very tap would
                // take it. The tap that sent the stream away leaves a picture
                // that only fades: a bar that opened there would be open when
                // the stream is back, with nothing to close it.
                let by_tap = opens.swap(false, Ordering::Relaxed);
                if by_tap && opened.canvas().contains(&of) {
                    opened.open(own, &drawn_at);
                    closes.restart();
                }
            })
    }

    fn after_layout(&self) {
        let line = self.bar.line.bounds();
        if line.width > 0.0 {
            set_if_changed(&self.line_size, Some((line.width, line.height)));
        }
        if self.card_came.swap(false, Ordering::Relaxed) {
            let card = [(self.name, &self.bar.card)];
            if self.model.under_pointer(card).is_some() {
                self.model.wait_for_a_move();
            }
        }
    }
}

impl StreamInWindow {
    /// The keyboard can be on `stops` of the bar from now on. Leads it there where
    /// it is about to come into the bar, and returns the place it comes to; and on
    /// from a control that is not there any more, to the picture, or in a
    /// stream that is alone to the first there is.
    fn keyboard_enters(
        &self,
        ctx: &mut Ctx,
        props: &StreamInWindowProps,
        stops: Vec<BarControl>,
    ) -> Option<End> {
        let InWindow {
            holding,
            controls,
            enters: asked,
            ..
        } = &self.bar;
        let mut before = self.stops.lock().unwrap_or_else(PoisonError::into_inner);
        let was_there = |control: &BarControl| before.contains(control);
        let ringed = holding.bar.focus_visible_within_signal().get_untracked();
        let on = controls.focused().filter(|_| ringed).filter(was_there);
        let enters = asked.get().or(on.map(End::At));
        let gone = matches!(enters, Some(End::At(control)) if !stops.contains(&control));
        let has_bar = !stops.is_empty();
        *before = stops;
        if gone && !props.fills_canvas {
            asked.set(None);
            ctx.focus_handle().focus_visible(&props.stop);
            return None;
        }
        let enters = if gone {
            Some(End::First)
        } else {
            asked.get_untracked()
        }?;
        holding.entered();
        if !has_bar {
            // There is no bar to come to: on to its tile in the strip.
            asked.set(None);
            props.model.passes_the_keyboard(PassedTo::Strip(props.name));
            return None;
        }
        set_if_changed(asked, Some(enters));
        let place = match enters {
            End::First => &holding.bar,
            End::Last => controls.of(BarControl::FullScreen),
            End::At(control) => controls.of(control),
        };
        ctx.focus_handle().focus_visible(place);
        Some(enters)
    }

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
pub(super) fn stand_ins(
    model: &ShellModel,
    window: &InWindow,
    (place, on): (Place<'_>, OnPicture),
) -> Row {
    let first = if on.controls().back {
        back_name(model)
    } else {
        msg::control_mute_stream()
    };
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
        .child(stop(End::First, "stream-stand-in-first", first))
        .child(stop(
            End::Last,
            "stream-stand-in-last",
            msg::control_fullscreen(),
        ))
}
