//! How loud the stream on the stage is for the user: a button on its picture
//! that opens into a slider, with what mutes the stream beside it. It lies
//! there on the stage and where the stream fills the phone, belongs to the
//! stream it is mounted for, and folds up by itself.

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
        events::{KeyboardEvent, MouseEvent, TouchEvent},
        window::WindowHandle,
    },
    components::{Button, Row, Stack},
    core::{ElementRef, Signal},
    layout::{Alignment, layout_kind::Justify},
    node::{CursorIcon, Element, HitTestBehavior, padding::Padding},
};

use super::{
    frame::{ICON, TARGET},
    navigation::Navigation,
    open_volume::Opening,
    over_picture::part,
    slider::{slides, tick_unchanged},
    stage_sound::StageSound,
};
use crate::{
    components::{
        control::{Named, Said, control, stop},
        icon::{Icon, icon},
        stream_view::FULLSCREEN_BAR_LINGER,
        surface::{FILL, surfaced},
        tokens,
    },
    model::StreamView,
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{figures, fixed},
    },
    view_model::ShellModel,
};

/// Narrower than this the open part leaves the value to the slider.
const WITH_VALUE: f32 = 220.0;
/// The room of the value, and what it keeps to the end of the part.
const VALUE: f32 = 40.0;
const AFTER_VALUE: f32 = 14.0;
/// What the slider keeps to the speaker and to the value.
const BESIDE_SPEAKER: f32 = 4.0;
const BESIDE_VALUE: f32 = 12.0;

#[derive(Clone, PartialEq)]
pub(super) struct StreamVolumeProps {
    pub(super) navigation: Navigation,
    pub(super) sound: StageSound,
    /// It lies on a picture that fills the phone.
    pub(super) is_filled: bool,
    /// Width of the open part. The button stands at its right end.
    pub(super) width: f32,
}

/// The volume as a part of the picture, at the place `at` it opens to. Another
/// stream has one of its own, which begins closed.
pub(super) fn volume_part(
    tokens: &Tokens,
    props: StreamVolumeProps,
    at: (f32, f32),
    exit: Exit,
) -> Stack {
    let (owner, source) = props.sound.stream;
    let key = format!("volume-{}-{}", owner.0, source.slug());
    let size = (props.width, TARGET);
    part(&key, at, size, Element::component::<StreamVolume>(props))
        .entering(tokens.motion, Enter::Fade)
        .leaving(tokens.motion, exit)
}

/// What one time it is open has of its own. The toolkit lets a finger go on
/// with whatever slider has the value it landed on, so each has another.
#[derive(Clone)]
struct Hand {
    opening: Opening,
    value: Signal<i32>,
    /// A finger is on the slider.
    is_held: Signal<bool>,
    /// The fingers on any of it.
    fingers: Signal<u32>,
    has_keyboard: Signal<bool>,
}

impl Hand {
    fn new(opening: Opening, volume: i32) -> Self {
        Self {
            opening,
            value: Signal::new(volume),
            is_held: Signal::new(false),
            fingers: Signal::new(0),
            has_keyboard: Signal::new(false),
        }
    }
}

/// The speaker as a button without a look of its own: it stands on the chip.
fn speaker(tokens: &Tokens, button: Button, is_muted: bool) -> Button {
    let glyph = if is_muted {
        Icon::SpeakerOff
    } else {
        Icon::Speaker
    };
    button
        .size(TARGET, TARGET)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .rounded(RADIUS_CONTROL)
        .child(icon(glyph, ICON, tokens.text))
}

/// What is open, and what kept it so when it was drawn last.
struct Held {
    hand: Hand,
    was_touched: bool,
    was_kept: bool,
}

struct StreamVolume {
    held: Arc<Mutex<Option<Held>>>,
    /// Folds up what nobody touches.
    folds: Timeout,
    /// It was open before: the button comes back.
    was_open: AtomicBool,
    button: ElementRef,
    slider: ElementRef,
}

fn lock(held: &Mutex<Option<Held>>) -> MutexGuard<'_, Option<Held>> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Component for StreamVolume {
    type Props = StreamVolumeProps;

    fn create(ctx: &mut Ctx) -> Self {
        let volume = ctx.props::<StreamVolumeProps>().navigation.volume().clone();
        let held: Arc<Mutex<Option<Held>>> = Arc::default();
        let folds = ctx.create_timeout(FULLSCREEN_BAR_LINGER, {
            let held = Arc::clone(&held);
            move || {
                let opening = lock(&held).as_ref().map(|held| held.hand.opening);
                // It may be open elsewhere by now.
                if opening.is_some_and(|opening| volume.is(opening)) {
                    volume.fold();
                }
            }
        });
        Self {
            held,
            folds,
            was_open: AtomicBool::new(false),
            button: ElementRef::new(),
            slider: ElementRef::new(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let props = ctx.props::<StreamVolumeProps>().clone();
        let StreamVolumeProps {
            navigation,
            sound,
            is_filled,
            ..
        } = &props;
        let volume = navigation.volume();
        let opening = volume.of(sound.stream, *is_filled);
        let hand = self.follow(ctx, navigation, opening, sound.volume);
        let all = Stack::new()
            .size(FILL, FILL)
            // Beside the button the picture is pressed.
            .hit_test(HitTestBehavior::ContentOnly)
            .keeps_leaving()
            .child(self.ground(&tokens, &props, hand.is_some()));
        match hand {
            Some(hand) => {
                let open = self.open(&tokens, &ctx.window(), &props, &hand);
                all.child(open.key(format!("open-{}", hand.opening.number)))
            }
            None => all,
        }
    }
}

impl StreamVolume {
    /// Goes on with what is open now, which is at `volume`: gives the keyboard
    /// to it and back, and lets its time run while nothing keeps it.
    fn follow(
        &self,
        ctx: &mut Ctx,
        navigation: &Navigation,
        opening: Option<Opening>,
        volume: i32,
    ) -> Option<Hand> {
        let mut held = lock(&self.held);
        let Some(opening) = opening else {
            let last = held.take()?;
            self.folds.cancel();
            let had_keyboard = last.hand.has_keyboard.get_untracked();
            if navigation.volume().takes_back() && had_keyboard {
                ctx.focus_handle().focus_visible(&self.button);
            }
            return None;
        };
        if held
            .as_ref()
            .is_none_or(|held| held.hand.opening != opening)
        {
            self.was_open.store(true, Ordering::Relaxed);
            self.folds.restart();
            if navigation.model().pressed_by_key() {
                ctx.focus_handle().focus_visible(&self.slider);
            }
            *held = Some(Held {
                hand: Hand::new(opening, volume),
                was_touched: false,
                was_kept: false,
            });
        }
        let held = held.as_mut()?;
        let is_touched = held.hand.fingers.get() > 0;
        if held.was_touched && !is_touched {
            // The toolkit gives a slider the keyboard with the finger.
            ctx.blur();
        }
        let is_kept = is_touched || held.hand.has_keyboard.get();
        if is_kept && !held.was_kept {
            self.folds.cancel();
        } else if held.was_kept && !is_kept {
            self.folds.restart();
        }
        (held.was_touched, held.was_kept) = (is_touched, is_kept);
        if held.hand.value.get_untracked() != volume {
            held.hand.value.set(volume);
        }
        Some(held.hand.clone())
    }

    /// The chip under all of it, which grows out of the button to the left
    /// and folds back into it. Folded up, it is the button.
    fn ground(&self, tokens: &Tokens, props: &StreamVolumeProps, is_open: bool) -> Row {
        let chip = if is_open { props.width } else { TARGET };
        let ground = surfaced!(
            Row::new().size(chip, TARGET).justify(Justify::End),
            Surface {
                radius: RADIUS_CONTROL,
                ..tokens.overlay_chip
            }
        );
        // Its right end stays where it is, whatever its width.
        let place = Row::new()
            .size(FILL, FILL)
            .justify(Justify::End)
            .hit_test(HitTestBehavior::ContentOnly);
        let place = if tokens.motion.is_reduced() {
            // Two that fade through each other, where they stand.
            place
                .key(if is_open { "ground-open" } else { "ground" })
                .entering(tokens.motion, Enter::Fade)
                .leaving(tokens.motion, Exit::Fade)
        } else {
            place.key("ground")
        };
        let ground = ground.unfolds(tokens.motion);
        if is_open {
            return place.child(ground).pointer_events_none();
        }
        let (stream, is_filled) = (props.sound.stream, props.is_filled);
        let button = stop(tokens).cursor(CursorIcon::Pointer);
        let button = speaker(tokens, button, props.sound.is_muted)
            .ref_element(self.button.clone())
            .id("phone-stream-volume")
            .expanded(false)
            .on_click(
                props
                    .navigation
                    .on_press(move |navigation| navigation.volume().open(stream, is_filled)),
            )
            .named(msg::control_stream_volume());
        let mut sign = Stack::new().key("button").size(TARGET, TARGET);
        if self.was_open.load(Ordering::Relaxed) {
            sign = sign.entering(tokens.motion, Enter::Fade);
        }
        place.child(ground.pressable().child(sign.child(button)))
    }

    /// What mutes the stream, the slider, and the value it stands at.
    fn open(
        &self,
        tokens: &Tokens,
        window: &WindowHandle,
        props: &StreamVolumeProps,
        hand: &Hand,
    ) -> Row {
        let StreamVolumeProps {
            navigation, sound, ..
        } = props;
        let (ink, fill) = if sound.is_muted {
            (tokens.text_muted, tokens.text_muted)
        } else {
            (tokens.text, tokens.accent)
        };
        let mute = speaker(tokens, control(tokens), sound.is_muted)
            .id("phone-stream-mute")
            .switched(sound.is_muted)
            .on_click(sound.toggles_mute(window))
            .named(msg::control_mute_stream());
        let slider = slides(
            tokens,
            ("phone-stream-volume-slider", msg::control_stream_volume()),
            (hand.value.clone(), (0, StreamView::VOLUME_MAX)),
            fill,
            &hand.is_held,
            {
                let (volume, sound) = (navigation.volume().clone(), sound.clone());
                let (hand, waits) = (hand.clone(), self.waits(hand));
                let window = window.clone();
                move |percent| {
                    if volume.is(hand.opening) {
                        sound.set_volume(hand.value.get_untracked());
                        waits();
                        tick_unchanged(&window, percent);
                    }
                }
            },
        );
        let has_value = props.width >= WITH_VALUE;
        let beside = Padding::new().left(BESIDE_SPEAKER);
        let beside = if has_value {
            beside.right(BESIDE_VALUE)
        } else {
            beside
        };
        let slider = slider.ref_element(self.slider.clone());
        let row = Row::new()
            .size(FILL, FILL)
            .padding_right(AFTER_VALUE)
            .align_items(Alignment::Center)
            .child(mute)
            .child(Row::new().flex(1.0).padding_custom(beside).child(slider));
        let row = if has_value {
            let said = msg::common_percent(sound.volume);
            let value = figures(fixed(TextRole::Control, ink, &said));
            row.child(
                Row::new()
                    .min_width(VALUE)
                    .justify(Justify::End)
                    .child(value.id("phone-stream-volume-value")),
            )
        } else {
            row
        };
        self.kept(row, navigation.model(), hand)
            .id("phone-stream-volume-open")
            .entering(tokens.motion, Enter::Fade)
            .leaving(tokens.motion, Exit::Fade)
    }

    /// Lets the time of `hand` begin anew, unless something keeps it open.
    fn waits(&self, hand: &Hand) -> impl Fn() + Send + Sync + 'static {
        let (folds, hand) = (self.folds.clone(), hand.clone());
        move || {
            if hand.fingers.get_untracked() == 0 && !hand.has_keyboard.get_untracked() {
                folds.restart();
            }
        }
    }

    /// `row` with what keeps it open: a finger on any of it, and the
    /// keyboard in it.
    fn kept(&self, row: Row, model: &ShellModel, hand: &Hand) -> Row {
        let (lands, lifts, lost) = (
            hand.fingers.clone(),
            hand.fingers.clone(),
            hand.fingers.clone(),
        );
        let less = |fingers: &Signal<u32>| fingers.update(|count| *count = count.saturating_sub(1));
        let (types, leaves) = (hand.has_keyboard.clone(), hand.has_keyboard.clone());
        let (enters, model) = (hand.has_keyboard.clone(), model.clone());
        let waits = self.waits(hand);
        row.on_touch_start(move |_: TouchEvent| lands.update(|count| *count += 1))
            .on_touch_end(move |_: TouchEvent| less(&lifts))
            .on_touch_cancel(move |_: TouchEvent| less(&lost))
            .on_mouse_down_passive(move |_: MouseEvent| waits())
            .on_key_down(move |event: KeyboardEvent| {
                if event.focus_within {
                    types.set(true);
                }
            })
            .on_focus(move || {
                // A finger and the mouse give the slider the focus too.
                if model.pressed_by_key() {
                    enters.set(true);
                }
            })
            .on_blur(move || leaves.set(false))
    }
}
