//! The buttons in the middle of the tile of a stream: what each does, what it
//! looks like and what it is called, and the guard against the second press
//! of a double one ([`OnePress`]).

use std::sync::{Arc, Mutex, PoisonError};

use lurq::{
    app::ctx::{Ctx, Timeout},
    components::{Button, Row},
    layout::{Alignment, layout_kind::ShrinkLimit},
    node::{CursorIcon, color::Color, padding::Padding},
};

use super::{MIDDLE, Shown, StreamTileProps};
use crate::{
    commands::Command,
    components::{
        control::{Said, Waits, control_around},
        icon::{Icon, icon},
        stream_strip::SECOND_PRESS,
        surface::{FILL, surfaced},
    },
    model::{StreamName, StreamSource},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens, tokens::RADIUS_CHIP, typography::text,
    },
};

/// What is dimmed on a button that does nothing now.
const DISABLED: f32 = 0.45;

/// What a button of a tile does with the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    /// Puts it in the place of all that is on the canvas.
    Watch,
    /// Puts it beside the others.
    Add,
    /// Leaves it alone of all that are watched.
    Stop,
    /// Brings it back from its own window.
    Return,
}

impl Act {
    pub(super) const fn command(self, stream: StreamName) -> Command {
        match self {
            Self::Watch => Command::WatchStream(stream.0, stream.1),
            Self::Add => Command::AddStream(stream),
            Self::Stop => Command::LeaveStream(stream),
            Self::Return => Command::ReturnStream(stream),
        }
    }

    /// Its icon, its word, and the room at its left.
    fn look(self) -> (Icon, &'static str, f32) {
        match self {
            Self::Watch => (Icon::Screen, msg::room_watch(), 12.0),
            Self::Add => (Icon::Plus, msg::strip_add(), 10.0),
            Self::Stop => (Icon::Close, msg::strip_stop(), 10.0),
            Self::Return => (Icon::PopIn, msg::stream_bring_back(), 10.0),
        }
    }

    /// What a screen reader calls it: with the stream it is for.
    fn name(self, props: &StreamTileProps) -> String {
        let owner = &props.owner.name;
        let camera = props.stream.source == StreamSource::Camera;
        match (self, props.is_self, camera) {
            (Self::Watch, true, true) => msg::control_strip_watch_your_camera().to_owned(),
            (Self::Watch, true, false) => msg::control_strip_watch_your_screen().to_owned(),
            (Self::Watch, false, true) => msg::control_strip_watch_camera(owner),
            (Self::Watch, false, false) => msg::control_strip_watch_screen(owner),
            (Self::Add, true, true) => msg::control_strip_add_your_camera().to_owned(),
            (Self::Add, true, false) => msg::control_strip_add_your_screen().to_owned(),
            (Self::Add, false, true) => msg::control_strip_add_camera(owner),
            (Self::Add, false, false) => msg::control_strip_add_screen(owner),
            (Self::Stop, true, true) => msg::control_strip_stop_your_camera().to_owned(),
            (Self::Stop, true, false) => msg::control_strip_stop_your_screen().to_owned(),
            (Self::Stop, false, true) => msg::control_strip_stop_camera(owner),
            (Self::Stop, false, false) => msg::control_strip_stop_screen(owner),
            (Self::Return, true, true) => msg::control_strip_return_your_camera().to_owned(),
            (Self::Return, true, false) => msg::control_strip_return_your_screen().to_owned(),
            (Self::Return, false, true) => msg::control_strip_return_camera(owner),
            (Self::Return, false, false) => msg::control_strip_return_screen(owner),
        }
    }
}

/// How a button of a tile stands right now.
#[derive(Clone, Copy)]
pub(super) struct Stands<'a> {
    /// Why it does nothing.
    pub(super) refused: Option<&'a str>,
    /// It is seen: the pointer or the keyboard is on the tile.
    pub(super) seen: bool,
    /// The ring of the keyboard is on it.
    pub(super) ringed: bool,
}

/// The button that does `act`. The keyboard and a screen reader have it all
/// the time, with nothing drawn of it until it is `seen`. Refused, it is
/// called by the reason too. The caller gives it its id, its place and its
/// `on_click`.
pub(super) fn button(
    tokens: &Tokens,
    props: &StreamTileProps,
    act: Act,
    stands: Stands<'_>,
) -> Button {
    let mut button = control_around()
        .height(MIDDLE)
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::Content)
        .keeps_leaving();
    if stands.seen {
        button = button.child(
            face(tokens, act, stands)
                .entering(tokens.motion, Enter::Fade)
                .leaving(tokens.motion, Exit::Fade),
        );
    }
    let name = act.name(props);
    match stands.refused {
        None => button.called(&name),
        Some(reason) => button
            .waits()
            .cursor(CursorIcon::Default)
            .called(&format!("{name}. {reason}")),
    }
}

/// What is seen of a button. Its words change in place.
fn face(tokens: &Tokens, act: Act, stands: Stands<'_>) -> Row {
    let (glyph, word, left) = act.look();
    let (color, ring) = if act == Act::Watch {
        (tokens.on_accent, tokens.on_accent)
    } else {
        (tokens.text, tokens.focus_ring)
    };
    let shown = if stands.refused.is_some() {
        DISABLED
    } else {
        1.0
    };
    let mut said = Row::new()
        .height(FILL)
        .padding_custom(Padding::new().left(left).right(12.0))
        .spacing(8.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::Content)
        .child(giving_way(glyph, color).opacity(shown))
        .child(text(TextRole::LabelStrong, color, word).opacity(shown));
    if stands.refused.is_none() && act != Act::Watch {
        said = said.hover_fill(tokens.control_hover.fill);
    }
    let surface = if act == Act::Watch {
        Surface {
            fill: tokens.accent,
            border: tokens.accent,
            radius: RADIUS_CHIP,
        }
    } else {
        Surface {
            fill: tokens.overlay_chip.fill,
            border: tokens.control_hover.border,
            radius: RADIUS_CHIP,
        }
    };
    surfaced!(Row::new().key("face").height(FILL), surface)
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::Content)
        .ringed_while(stands.ringed, ring)
        .child(said)
}

/// An icon before a word, which goes where there is no room for both.
pub(super) fn giving_way(glyph: Icon, color: Color) -> Row {
    Row::new()
        .flex_shrink(1.0)
        .shrink_order(-1)
        .shrink_limit(ShrinkLimit::Drop)
        .child(icon(glyph, 14.0, color))
}

/// Lets one press through and none that follows it at once, when the first
/// one changed what the buttons do: another one is under the pointer by then,
/// and "Watch" there would put away every other stream. A key that is held is
/// one press.
#[derive(Clone)]
pub(super) struct OnePress {
    /// Whether the stream was watched when a press was let through.
    pressed: Arc<Mutex<Option<Shown>>>,
    ends: Timeout,
}

impl OnePress {
    pub(super) fn new(ctx: &mut Ctx) -> Self {
        let pressed = Arc::new(Mutex::default());
        let ends = ctx.create_timeout(SECOND_PRESS, {
            let pressed = Arc::clone(&pressed);
            move || forget(&pressed)
        });
        Self { pressed, ends }
    }

    /// Whether this press, on the tile of a stream that is `shown`, is one to
    /// answer.
    pub(super) fn takes(&self, shown: Shown) -> bool {
        self.ends.restart();
        let mut pressed = self.pressed.lock().unwrap_or_else(PoisonError::into_inner);
        *pressed.get_or_insert(shown) == shown
    }

    /// The pointer went elsewhere: what it presses next is meant.
    pub(super) fn is_over(&self) {
        forget(&self.pressed);
    }
}

fn forget(pressed: &Mutex<Option<Shown>>) {
    *pressed.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
