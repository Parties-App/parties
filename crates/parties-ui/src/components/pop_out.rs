//! The window of a stream that was popped out: the stream alone, with
//! nothing around it.
//!
//! [`PopOut`] is the root of that window. It belongs to one stream by its name
//! ([`PopOutProps::stream`]) and never shows another; several streams have a
//! window each. It draws the picture of the stream (`stream_picture`) and
//! nothing of the room: no camera in a corner, no strip of people, no bar. Two
//! controls are there while the pointer is over the window, and leave when it
//! leaves; a finger brings them with its first tap, for a while. One puts the
//! stream back into the main window ([`Command::ReturnStream`]), one closes it
//! ([`Command::LeaveStream`]). The picture moves the window when it is dragged,
//! and the edges change its size.
//!
//! For the keyboard, once the window has it: Tab brings the controls and
//! goes to the first of them, the arrows move the window, and with Shift
//! they change its size.
//!
//! The window is the toolkit's and the system's; what is decided here needs
//! neither and is the model's: the stream is in its own window for as long
//! as the state says so ([`StreamView::popped_out`]). When it no longer
//! does (the stream ended, the room was left, the user put it back or
//! closed it) the window closes ([`OwnWindow::follow`]). It remembers where the
//! window is ([`OwnWindow::is_at`]) and keeps it in the shape of its picture
//! when that shape changes ([`PopOutPlace::fitted`]).
//!
//! It opens above the other windows and without the keyboard focus
//! (`window::open_pop_out`); from then on a press on it may give it the
//! focus like any window. One thing the toolkit cannot do is the platform
//! shell's ([`PopOutProps::hold_shape`]): keeping its proportions while an
//! edge is dragged.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, FrameCallback, Timeout},
        events::{KeyboardEvent, MouseButton, MouseEvent, PointerKind},
        window::{WindowHandle, WindowIcon},
    },
    components::{Row, Stack},
    core::{ElementRef, Signal},
    layout::{Alignment, layout_kind::Justify},
    node::{CursorIcon, Element},
};

use super::{
    control::{Named, arrow, control},
    icon::{Icon, icon},
    press_shield::{PressShield, PressShieldProps},
    stream_view::problem,
    surface::{FILL, surfaced},
    swallow_press,
};
use crate::{
    commands::Command,
    model::{Desk, PopOutPlace, Proportions, RoomStream, ScaledPlace, StreamName, StreamView},
    msg,
    theme::{Animated, Enter, Exit, Motion, Surface, Tokens, tokens::RADIUS_CONTROL},
    view_model::{
        ShellModel,
        watched::{OwnWindow, STAYS_OPEN},
    },
};

mod edges;
mod native;
mod picture;
mod title;

pub(crate) use self::native::native;
#[cfg(feature = "window")]
pub(crate) use self::title::title_in;
pub use native::{HoldShape, NativeWindow};

use self::{
    edges::resize_zones,
    picture::{PopOutPicture, PopOutPictureProps},
};

/// Side of a control, and its distance from the edges of the window.
const CONTROL: f32 = 30.0;
const CONTROL_INSET: f32 = 10.0;

/// What the window of a popped-out stream is mounted with.
#[derive(Clone)]
pub struct PopOutProps {
    /// The state of the main window.
    pub model: ShellModel,
    /// The stream this window is of. It shows that one or closes.
    pub stream: StreamName,
    /// The platform's part; without it a drag of an edge gives the picture
    /// bars.
    pub hold_shape: Option<HoldShape>,
    /// The icon the host gave the main window; without one the system's
    /// choice.
    pub icon: Option<WindowIcon>,
}

impl PopOutProps {
    /// A window of `stream` that the platform does nothing for: what a
    /// fixture and a test mount.
    pub fn plain(model: ShellModel, stream: StreamName) -> Self {
        Self {
            model,
            stream,
            hold_shape: None,
            icon: None,
        }
    }
}

/// The window is mounted once: its properties are the same for as long as
/// it lives.
impl PartialEq for PopOutProps {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
            && self.stream == other.stream
            && self.icon == other.icon
            && match (&self.hold_shape, &other.hold_shape) {
                (Some(mine), Some(theirs)) => Arc::ptr_eq(mine, theirs),
                (None, None) => true,
                _ => false,
            }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where `window` is, and how large, in the pixels of its screen.
pub(crate) fn place_of(window: &WindowHandle) -> PopOutPlace {
    let info = window.info();
    PopOutPlace {
        x: info.x,
        y: info.y,
        width: info.resolved_width.round().max(0.0) as u32,
        height: info.resolved_height.round().max(0.0) as u32,
    }
}

/// Shows or hides the controls.
fn show_controls(controls: &Signal<bool>, on: bool) {
    if controls.get_untracked() != on {
        controls.set(on);
    }
}

/// The root of the window of a popped-out stream.
pub struct PopOut {
    own: OwnWindow,
    /// Whether the two controls are shown: the pointer is over the window,
    /// or the keyboard on one of them.
    controls: Signal<bool>,
    /// Where they are.
    bar: ElementRef,
    /// Tab brought them, and the next render, which draws them, gives them
    /// the keyboard.
    enters: Arc<AtomicBool>,
    /// The keyboard is on one of them.
    keyboard: Arc<AtomicBool>,
    /// A finger brought them. It is gone by then, and they go after a while.
    tapped: Arc<AtomicBool>,
    closes: Timeout,
    /// The proportions the window was last brought into.
    fitted: Arc<Mutex<Option<Proportions>>>,
    /// Tells the platform the proportions, in the next frames until it has
    /// them; `None` without a platform.
    hold: Option<FrameCallback>,
}

impl Component for PopOut {
    type Props = PopOutProps;

    fn create(ctx: &mut Ctx) -> Self {
        let props = ctx.props::<PopOutProps>().clone();
        let controls = ctx.signal(false);
        let fitted: Arc<Mutex<Option<Proportions>>> = Arc::default();
        let window = ctx.window();
        let hold = props.hold_shape.map(|hold_shape| {
            let (fitted, window) = (Arc::clone(&fitted), window.clone());
            // Until there is a picture's shape to hold, and from then on
            // until the platform holds it.
            ctx.on_frame(move |_| {
                let shape = *lock(&fitted);
                shape.is_some_and(|shape| !hold_shape(native(&window), shape))
            })
        });

        // The system or the user closes the window (Alt+F4, the taskbar):
        // that is the control that closes the stream. The request itself
        // is dropped, which keeps the window; it goes when the state says
        // that the stream is no longer here.
        let PopOutProps { model, stream, .. } = props;
        window.on_close_requested({
            let model = model.clone();
            move |_request| model.dispatch(Command::LeaveStream(stream))
        });
        // Heard as the state says so and not once the window is drawn: one that
        // is minimised is not.
        let own = OwnWindow::new(model.clone(), stream, window.clone());
        ctx.watch(&model.watching_signal(), {
            let own = own.clone();
            move |watching| own.follow(watching)
        });
        // It is made as a window that never takes the focus, and the
        // toolkit then shows it without giving it that. From there on a
        // press on it is a press on any window.
        window.set_no_activate(false);
        window.set_rounded_corners(true);
        if props.icon.is_some() {
            window.set_icon(props.icon);
        }
        let (keyboard, tapped) = (Arc::<AtomicBool>::default(), Arc::<AtomicBool>::default());
        let closes = ctx.create_timeout(STAYS_OPEN, {
            let (keyboard, tapped) = (Arc::clone(&keyboard), Arc::clone(&tapped));
            let controls = controls.clone();
            move || {
                let by_finger = tapped.swap(false, Ordering::AcqRel);
                if by_finger && !keyboard.load(Ordering::Acquire) {
                    show_controls(&controls, false);
                }
            }
        });
        Self {
            own,
            controls,
            bar: ElementRef::new(),
            enters: Arc::default(),
            keyboard,
            tapped,
            closes,
            fitted,
            hold,
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let props = ctx.props::<PopOutProps>().clone();
        let model = props.model;
        // This window has its own tree: the light becomes colours here as
        // in the shell.
        let tokens = Tokens::for_light(model.light());
        let tokens = if model.backdrop_blur() {
            tokens
        } else {
            tokens.without_backdrop_blur()
        };
        // And how much it moves, as in the shell.
        let tokens = tokens
            .with_motion(Motion::reduced_if(
                ctx.reduced_motion() || model.reduce_motion(),
            ))
            .with_language(model.language());
        ctx.provide_if_changed(tokens);
        let window = ctx.window();

        let empty = || {
            Stack::new()
                .id("pop-out")
                .width(FILL)
                .height(FILL)
                .background(tokens.well.fill)
        };
        // It may have changed between the opening of the window and now.
        model
            .watching_signal()
            .with(|watching| self.own.follow(watching));
        if self.own.closes() {
            // What is drawn until the toolkit has closed it is marked as
            // closed.
            return empty().class("closed");
        }
        // The party in front may be another one than that of the room.
        let (room, me) = model.room_of_voice();
        let stream = room.as_ref().and_then(|room| room.stream(props.stream));
        let (Some(stream), Some(view)) = (stream, model.watched(props.stream)) else {
            // The room and what is watched are told one after the other: the
            // window goes with what is watched.
            return empty();
        };

        window.set_title(title::title(room.as_ref(), me, props.stream));
        self.own.has_keyboard(window.info().is_focused);
        self.keep_place(&window);
        self.keep_shape(&model, &window, stream);

        let (width, height) = (window.logical_width(), window.logical_height());
        let mut root = empty()
            .clip()
            // The controls fade as they come and go.
            .keeps_leaving()
            .cursor(CursorIcon::Move)
            // The picture is what the window is moved by. The first tap of a
            // finger brings the controls: it lands before they are there, and
            // presses none of them.
            .on_mouse_down({
                let (own, controls) = (self.own.clone(), self.controls.clone());
                let (tapped, closes) = (Arc::clone(&self.tapped), self.closes.clone());
                let window = window.clone();
                move |event: MouseEvent| {
                    if event.button == MouseButton::Left {
                        if !own.pointer_hovers() && event.pointer_kind != PointerKind::Mouse {
                            tapped.store(true, Ordering::Release);
                            show_controls(&controls, true);
                            closes.restart();
                        }
                        window.start_drag();
                        event.prevent_default();
                    }
                }
            })
            // The controls are there for as long as the pointer is over
            // the window. That is told by a move and not by the entering: a
            // window that opens under the pointer is never entered.
            .on_mouse_move({
                let (own, controls) = (self.own.clone(), self.controls.clone());
                let tapped = Arc::clone(&self.tapped);
                move |event: MouseEvent| {
                    if own.pointer_moved(&event) {
                        tapped.store(false, Ordering::Release);
                        show_controls(&controls, true);
                    }
                }
            })
            .on_mouse_leave({
                let (controls, keyboard) = (self.controls.clone(), Arc::clone(&self.keyboard));
                let (own, tapped) = (self.own.clone(), Arc::clone(&self.tapped));
                move || {
                    own.pointer_left();
                    let stays = keyboard.load(Ordering::Acquire) || tapped.load(Ordering::Acquire);
                    if !stays {
                        show_controls(&controls, false);
                    }
                }
            })
            .on_key_down({
                let (controls, enters) = (self.controls.clone(), Arc::clone(&self.enters));
                let (window, fitted) = (window.clone(), Arc::clone(&self.fitted));
                let own = self.own.clone();
                move |event: KeyboardEvent| {
                    if own.has_pressed(&event) {
                        event.prevent_default();
                        event.stop_propagation();
                    } else if event.key == "Tab" && !controls.get_untracked() {
                        event.prevent_default();
                        enters.store(true, Ordering::Release);
                        controls.set(true);
                    } else if let Some(way) = arrow(&event) {
                        event.prevent_default();
                        let shape = lock(&fitted).unwrap_or_default();
                        let place = place_of(&window);
                        if event.shift {
                            let to = place.sized_by_key(way, shape);
                            window.resize(to.width, to.height);
                        } else {
                            let to = place.moved_by_key(way);
                            window.move_to(to.x, to.y);
                        }
                    }
                }
            })
            .on_key_up({
                let own = self.own.clone();
                move |event: KeyboardEvent| own.key_let_go(&event)
            });
        root = root.child(content(&tokens, &model, stream, &view));
        for zone in resize_zones(&window, width, height) {
            root = root.child(zone);
        }
        if self.controls.get() {
            if self.enters.swap(false, Ordering::AcqRel) {
                ctx.focus_handle().focus_visible(&self.bar);
            }
            let (came, left) = (Arc::clone(&self.keyboard), Arc::clone(&self.keyboard));
            let shown = self.controls.clone();
            root = root.child(
                controls(&tokens, &self.own, view.name(), width)
                    .ref_element(self.bar.clone())
                    .on_focus(move || came.store(true, Ordering::Release))
                    .on_blur(move || {
                        left.store(false, Ordering::Release);
                        show_controls(&shown, false);
                    }),
            );
        }
        root.child(Element::component::<PressShield>(PressShieldProps {
            model,
            window: self.own.name(),
        }))
    }
}

impl PopOut {
    /// Remembers where the window is: that of its stream opens there again, and
    /// the next one of another.
    fn keep_place(&self, window: &WindowHandle) {
        let info = window.info();
        // Before the system has made the window it is nowhere, and a
        // window that is minimised says nothing of where it is.
        if info.is_minimized || info.resolved_width < 1.0 || info.resolved_height < 1.0 {
            return;
        }
        self.own.is_at(ScaledPlace {
            place: place_of(window).on_the_desk(info.scale_factor),
            scale: Desk::units(info.scale_factor),
        });
    }

    /// Brings the window into the proportions of its picture when they are
    /// other than the ones it was last brought into: when it opens, and
    /// when the stream changes its size. A drag of an edge is kept in
    /// proportion by the platform, which is told the proportions here.
    fn keep_shape(&self, model: &ShellModel, window: &WindowHandle, stream: &RoomStream) {
        let info = window.info();
        let (width, height) = (
            info.resolved_width.round().max(0.0) as u32,
            info.resolved_height.round().max(0.0) as u32,
        );
        // Before the system has made the window there is nothing to bring
        // into shape; this is drawn again when it has a size.
        if width == 0 || height == 0 {
            return;
        }
        let proportions = model.proportions_of((stream.owner, stream.source));
        let changed = {
            let mut fitted = lock(&self.fitted);
            let changed = *fitted != Some(proportions);
            *fitted = Some(proportions);
            changed
        };
        if changed {
            if !proportions.fits(width, height) {
                let fitted = PopOutPlace {
                    x: info.x,
                    y: info.y,
                    width,
                    height,
                }
                .fitted(proportions);
                window.resize(fitted.width, fitted.height);
            }
            if let Some(hold) = &self.hold {
                hold.start();
            }
        }
    }
}

/// The picture of the stream, or the line that says why it has none.
fn content(tokens: &Tokens, model: &ShellModel, stream: &RoomStream, view: &StreamView) -> Element {
    if !view.problem.is_empty() {
        return problem(tokens, "stream-problem", &view.problem).into();
    }
    Element::component::<PopOutPicture>(PopOutPictureProps {
        model: model.clone(),
        stream: stream.clone(),
    })
}

/// The two controls, at the top right: back into the main window, and
/// close.
fn controls(tokens: &Tokens, own: &OwnWindow, stream: StreamName, width: f32) -> Row {
    let button = |id: &'static str, name: &str, glyph: Icon, command: Command| {
        let hover = tokens.control_hover.fill;
        surfaced!(
            control(tokens)
                .id(id)
                .size(CONTROL, CONTROL)
                .align_items(Alignment::Center)
                .justify(Justify::Center)
                .hover_tint(hover)
                // A press on a control does not move the window.
                .on_mouse_down(swallow_press)
                .on_click(own.changes_watching(command))
                .child(icon(glyph, 15.0, tokens.text)),
            Surface {
                radius: RADIUS_CONTROL,
                ..tokens.overlay_panel
            }
        )
        .named(name)
    };
    let wide = CONTROL * 2.0 + 6.0;
    Row::new()
        .id("pop-out-controls")
        .absolute(
            (width - wide - CONTROL_INSET).max(0.0),
            CONTROL_INSET,
            wide,
            CONTROL,
        )
        .spacing(6.0)
        .entering(tokens.motion, Enter::Fade)
        .leaving(tokens.motion, Exit::Fade)
        .child(button(
            "pop-out-return",
            msg::stream_bring_back(),
            Icon::PopIn,
            Command::ReturnStream(stream),
        ))
        .child(button(
            "pop-out-close",
            msg::common_close(),
            Icon::Close,
            Command::LeaveStream(stream),
        ))
}
