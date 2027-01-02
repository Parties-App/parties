//! A stream on the whole screen ([`StreamFullscreen`]) and the cursor
//! parking slot in the middle of its bar.

use core::time::Duration;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
        events::{KeyboardEvent, MouseEvent},
    },
    components::{Row, Stack},
    core::Signal,
    layout::{Alignment, layout_kind::Justify},
    node::{
        Element,
        border::{Border, BorderPlacement},
    },
};

use super::{
    Drawn, Place, Stops,
    holding::Holding,
    on_picture::{LARGE_SIZES, OnPicture},
    picture,
};
use crate::{
    components::{surface::FILL, tokens},
    model::WholeScreen,
    msg,
    theme::{Animated, Enter, Exit, TextRole, Tokens, typography::fixed},
    view_model::ShellModel,
};

/// How long what lies on a stream on the whole screen stays after the
/// pointer last moved: who shares it, and the bar of controls.
pub const FULLSCREEN_BAR_LINGER: Duration = Duration::from_secs(3);

/// How long a pointer stands still in the cursor parking slot until it is
/// parked: longer than one that only crosses the slot ever does.
pub const PARKING_REST: Duration = Duration::from_millis(200);

/// Width of the cursor parking slot in the middle of the bar.
pub(super) const SLOT_WIDTH: f32 = 168.0;

/// What the cursor parking slot does when the pointer comes into it and
/// when it leaves again. Only a stream on the whole screen has the slot.
pub(super) struct Parking {
    enter: Arc<dyn Fn() + Send + Sync>,
    leave: Arc<dyn Fn() + Send + Sync>,
    pub(super) holding: Holding,
}

/// Hides what lies on the picture once nothing holds it.
struct Lingering {
    hide: Timeout,
    /// The keyboard is in the bar.
    keyboard: AtomicBool,
    /// The slider of the volume is held.
    slider: AtomicBool,
}

impl Lingering {
    /// It hides [`FULLSCREEN_BAR_LINGER`] from now, unless something holds it.
    fn restart(&self) {
        if !self.keyboard.load(Ordering::Acquire) && !self.slider.load(Ordering::Acquire) {
            self.hide.restart();
        }
    }

    /// `holds`, one of the two above, now does (`now`) or no longer does.
    fn hold(&self, holds: &AtomicBool, now: bool) {
        if holds.swap(now, Ordering::AcqRel) == now {
            return;
        }
        if now {
            self.hide.cancel();
        } else {
            self.restart();
        }
    }
}

/// A watched stream on the whole screen: all the window draws.
///
/// Mounted by the shell while there is one ([`ShellModel::full_screen`]);
/// every panel gives way to it. Who shares the stream and the
/// bar of controls are there when it opens, fade in whenever the pointer
/// moves, and fade out [`FULLSCREEN_BAR_LINGER`] after it stopped, or
/// [`PARKING_REST`] after it stopped in the cursor parking slot. Tab brings them
/// back as well, with the keyboard on the first of them, and they stay for
/// as long as it is among them. Escape goes
/// back into the window, unless a dialog or a list is open over the
/// stream, which takes the key first.
///
/// The pointer of the mouse goes with them: it is hidden while nothing
/// lies on the picture and the pointer is over it ([`CursorIcon::None`](lurq::node::CursorIcon::None)),
/// and shown again by whatever brings the controls back. Over another
/// window, a dialog over the stream, and once the stream left the whole
/// screen the pointer shows as ever.
pub(crate) struct StreamFullscreen {
    model: ShellModel,
    /// Whether what lies on the picture is shown.
    overlays: Signal<bool>,
    /// Hides it again.
    lingering: Arc<Lingering>,
    /// The pointer is in the cursor parking slot.
    in_slot: Arc<AtomicBool>,
    /// Parks a pointer that stands still in the slot.
    park: Timeout,
    /// It came to rest there.
    parked: Arc<AtomicBool>,
    /// Where the pointer last was.
    pointer: Arc<PointerPlace>,
    /// The bar of controls, and what holds it.
    holding: Holding,
    /// Tab brought the bar back, and the next render, which draws it, gives
    /// it the keyboard.
    enters: Arc<AtomicBool>,
}

/// Where the pointer of the mouse last was over the stream.
#[derive(Default)]
struct PointerPlace(std::sync::Mutex<Option<(f32, f32)>>);

impl PointerPlace {
    /// Whether the pointer is somewhere else than at the last report. A
    /// window is told that the pointer moved when nothing did (what is
    /// under it changed, another window went away): that brings nothing
    /// back.
    fn moved_to(&self, place: (f32, f32)) -> bool {
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let moved = *last != Some(place);
        *last = Some(place);
        moved
    }
}

impl Component for StreamFullscreen {
    type Props = ShellModel;

    fn create(ctx: &mut Ctx) -> Self {
        let model = ctx.props::<ShellModel>().clone();
        let overlays = ctx.signal(true);
        let parked = Arc::new(AtomicBool::new(false));
        let hide = ctx.create_timeout(FULLSCREEN_BAR_LINGER, {
            let overlays = overlays.clone();
            move || overlays.set(false)
        });
        let park = ctx.create_timeout(PARKING_REST, {
            let (overlays, hide) = (overlays.clone(), hide.clone());
            let parked = Arc::clone(&parked);
            move || {
                parked.store(true, Ordering::Release);
                hide.cancel();
                overlays.set(false);
            }
        });
        // They are there when the stream opens, to say how to get back.
        hide.start();
        let lingering = Arc::new(Lingering {
            hide,
            keyboard: AtomicBool::new(false),
            slider: AtomicBool::new(false),
        });
        let holding = Holding::new(
            Arc::new({
                let lingering = Arc::clone(&lingering);
                move |here| lingering.hold(&lingering.keyboard, here)
            }),
            Arc::new({
                let lingering = Arc::clone(&lingering);
                move |held| lingering.hold(&lingering.slider, held)
            }),
        );
        Self {
            model,
            overlays,
            lingering,
            in_slot: Arc::default(),
            park,
            parked,
            pointer: Arc::default(),
            holding,
            enters: Arc::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let model = self.model.clone();
        let window = {
            let window = ctx.window();
            (window.logical_width(), window.logical_height())
        };
        let me = model.me();
        let rooms = model.voice_rooms();
        let room = me
            .room_here()
            .and_then(|own| rooms.iter().find(|room| room.id == own.id));
        let watched = model.full_screen().and_then(|what| {
            let WholeScreen::Stream(name) = what else {
                return None;
            };
            let stream = room?.stream(name)?;
            Some((stream, model.watched(name)?))
        });
        let parking = Parking {
            enter: Arc::new({
                let (in_slot, park) = (Arc::clone(&self.in_slot), self.park.clone());
                move || {
                    in_slot.store(true, Ordering::Release);
                    park.restart();
                }
            }),
            leave: Arc::new({
                let (overlays, lingering) = (self.overlays.clone(), Arc::clone(&self.lingering));
                let (in_slot, park) = (Arc::clone(&self.in_slot), self.park.clone());
                let parked = Arc::clone(&self.parked);
                move || {
                    in_slot.store(false, Ordering::Release);
                    park.cancel();
                    if parked.swap(false, Ordering::AcqRel) {
                        overlays.set(true);
                        lingering.restart();
                    }
                }
            }),
            holding: self.holding.clone(),
        };
        let shown = self.overlays.get();
        if shown && self.enters.swap(false, Ordering::AcqRel) {
            ctx.focus_handle().focus_visible(&self.holding.bar);
        }
        let stage = match (room, watched) {
            (Some(room), Some((stream, view))) => {
                let owner = room
                    .members
                    .iter()
                    .find(|member| member.user == stream.owner);
                let on = OnPicture::alone(window);
                let drawn = Drawn {
                    place: Place::Screen(&parking),
                    on,
                    overlays: shown,
                    card: on.card(None).filter(|_| view.diagnostics_open),
                    stops: Stops::All,
                };
                picture(&tokens, &model, stream, owner, &view, drawn)
            }
            // Between two updates of the state there is nothing to draw.
            _ => Stack::new().id("stream-view").background(tokens.well.fill),
        };
        let (overlays, lingering) = (self.overlays.clone(), Arc::clone(&self.lingering));
        let (parked, pointer) = (Arc::clone(&self.parked), Arc::clone(&self.pointer));
        let (in_slot, park) = (Arc::clone(&self.in_slot), self.park.clone());
        let (key_overlays, enters) = (self.overlays.clone(), Arc::clone(&self.enters));
        let holding = self.holding.clone();
        stage
            .width(FILL)
            .height(FILL)
            .on_key_down(move |event: KeyboardEvent| {
                if event.key == "Tab" && !key_overlays.get_untracked() {
                    event.prevent_default();
                    holding.entered();
                    enters.store(true, Ordering::Release);
                    key_overlays.set(true);
                }
            })
            .on_mouse_move(move |event: MouseEvent| {
                // A parked pointer brings nothing back until it leaves
                // its slot, and neither does one that did not move.
                if !pointer.moved_to((event.x, event.y)) || parked.load(Ordering::Acquire) {
                    return;
                }
                if !overlays.get_untracked() {
                    overlays.set(true);
                }
                lingering.restart();
                if in_slot.load(Ordering::Acquire) {
                    park.restart();
                }
            })
    }
}

/// The cursor parking slot: the middle of the bar, down to the edge of the
/// screen, which hides the pointer, and everything on the picture, while
/// the pointer rests in it.
///
/// The slot itself is always there and takes the pointer, or a parked
/// pointer would be under nothing and count as gone. What is drawn of it
/// is a part of the bar, as high as the bar and without a hole in it:
/// it is shown with the bar, `marked`, and fades with it.
pub(super) fn parking_slot(tokens: &Tokens, parking: &Parking, marked: bool) -> Stack {
    let (enter, leave) = (Arc::clone(&parking.enter), Arc::clone(&parking.leave));
    let slot = Stack::new()
        .id("cursor-parking-slot")
        .size(SLOT_WIDTH, LARGE_SIZES.bar + LARGE_SIZES.inset)
        .keeps_leaving()
        .on_mouse_enter(move || enter())
        .on_mouse_leave(move || leave());
    if !marked {
        return slot;
    }
    slot.child(
        Row::new()
            .id("cursor-parking-mark")
            .absolute(0.0, 0.0, SLOT_WIDTH, LARGE_SIZES.bar)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .background(tokens.parking)
            .border(Border::new(1.0, tokens.parking_line, BorderPlacement::Inside).dashed())
            .entering(tokens.motion, Enter::Fade)
            .leaving(tokens.motion, Exit::Linger)
            .child(fixed(
                TextRole::Caption,
                tokens.text_muted,
                msg::stream_parking_slot(),
            )),
    )
}
