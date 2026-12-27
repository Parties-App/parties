//! The user's own camera wherever the user sees it: its live picture, which is
//! a mirror for them alone, the switch that turns it on and off, and the
//! button that turns it to the other side of the phone.

use lurq::{
    app::window::{Haptic, WindowHandle},
    components::{Button, Row, Stack, Video},
    images::ImageData,
    layout::{Alignment, layout_kind::Justify},
    node::transform::Transform2D,
};

use super::{
    buttons::able,
    frame::{ICON, TARGET},
    over_picture::part,
    voice_strip::felt,
};
use crate::{
    commands::Command,
    components::{
        control::{Named, Said, control},
        icon::{Icon, icon},
        surface::{FILL, surfaced},
    },
    model::{OwnCamera, SelfState, StreamSource},
    msg,
    theme::{Animated, Surface, Tokens, tokens::RADIUS_CONTROL},
    view_model::ShellModel,
};

/// What of the button on the tile is drawn, and what that keeps to the edges.
const DRAWN: f32 = 36.0;
const DRAWN_EDGE: f32 = 6.0;

/// The last picture of a camera while the other one is opened.
const TURNING: f32 = 0.5;

/// The live picture of the user's camera, while it is on and there is one.
pub(super) fn live_picture(model: &ShellModel, me: &SelfState) -> Option<Stack> {
    if !me.streams.camera {
        return None;
    }
    let live = model.stream_surface(me.voice_user, StreamSource::Camera)?;
    Some(as_seen(live, me.own_camera))
}

/// `live` as the user sees themselves: it fills its place and is cut, and it is
/// fainter while the camera is being turned.
pub(super) fn as_seen(live: ImageData, own: OwnCamera) -> Stack {
    let mut picture = Video::new(live).cover().size(FILL, FILL);
    if own.is_mirrored() {
        // On the picture itself and on nothing around it: an animation of an
        // element takes the place of its transform.
        picture = picture.transform(Transform2D::scale(-1.0, 1.0));
    }
    Stack::new()
        .size(FILL, FILL)
        .opacity(if own.turning { TURNING } else { 1.0 })
        .follows_state()
        .child(picture)
}

/// `button` as a switch of the camera, which is on while it is sent. The caller
/// calls it `room-your-camera`.
pub(super) fn switches(
    button: Button,
    model: &ShellModel,
    window: &WindowHandle,
    me: &SelfState,
    is_able: bool,
) -> Button {
    let command = Command::ToggleStream(StreamSource::Camera);
    let act = felt(model, window, command, Haptic::Selection);
    able(button, is_able, act).switched(me.streams.camera)
}

/// The button on the user's own tile, `width` wide, that turns the camera while
/// it is on: smaller to the eye than to the finger.
pub(super) fn turn_on_tile(
    tokens: &Tokens,
    model: &ShellModel,
    window: &WindowHandle,
    me: &SelfState,
    width: f32,
) -> Option<Stack> {
    me.own_camera.other?;
    let drawn = surfaced!(
        Row::new()
            .size(DRAWN, DRAWN)
            .align_items(Alignment::Center)
            .justify(Justify::Center),
        Surface {
            radius: RADIUS_CONTROL,
            ..tokens.overlay_chip
        }
    );
    let button = control(tokens)
        .id("phone-tile-turn")
        .size(TARGET, TARGET)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .rounded(RADIUS_CONTROL)
        .child(drawn.child(icon(Icon::CameraRotate, ICON, tokens.text)));
    let act = felt(model, window, Command::TurnCamera, Haptic::Selection);
    let button = able(button, !me.own_camera.turning, act).named(msg::phone_turn_camera());
    let edge = DRAWN_EDGE - (TARGET - DRAWN) / 2.0;
    let at = (width - edge - TARGET, edge);
    Some(part("turn", at, (TARGET, TARGET), button))
}
