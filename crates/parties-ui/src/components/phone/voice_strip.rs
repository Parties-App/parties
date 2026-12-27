//! The voice strip over the tabs: the user is in a voice room, or on the way
//! into one, wherever in the application they are.

use lurq::{
    app::{
        component::Component,
        ctx::Ctx,
        events::MouseEvent,
        window::{Haptic, WindowHandle},
    },
    components::{Button, Column, Row, Stack},
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    buttons::icon_target,
    frame::{BAR_HEIGHT, Frame, GAP, MARGIN, TARGET},
    navigation::Navigation,
    own_camera::{live_picture, switches},
    voice_notice::VoiceNotice,
};
use crate::{
    commands::Command,
    components::{
        avatar::{AvatarLook, avatar},
        control::{INERT, Named, Off, Said, control},
        icon::Icon,
        surface::{FILL, glass},
        tokens,
    },
    model::{RoomActivity, SelfState},
    msg,
    theme::{
        Animated, Enter, Exit, TextRole, Tokens, motion::clear, tokens::RADIUS_CONTROL,
        typography::text,
    },
    view_model::ShellModel,
};

/// Side of the picture of the user.
const PICTURE: f32 = 36.0;
/// The edge of what their camera sees while they speak: as the ring around
/// their picture.
const SPEAKS: f32 = 2.0;

pub(super) struct VoiceStrip;

impl Component for VoiceStrip {
    type Props = Navigation;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let model = navigation.model().clone();
        let window = ctx.window();
        let me = model.me();
        let lost = is_lost(&model, &me);
        // Beside the tabs the words need all the room there is.
        let picture = (!Frame::of(ctx).low).then(|| own_picture(&tokens, &model, &me));
        let sees_camera = picture.as_ref().is_some_and(|picture| picture.is_live);

        let mut mic = mic_button(&tokens, &me).id("phone-strip-mic");
        mic = if lost || me.server_muted {
            mic.opacity(INERT).off()
        } else {
            mic.on_click(felt(
                &model,
                &window,
                Command::ToggleMute,
                Haptic::Selection,
            ))
        };
        let danger = (tokens.control_danger, tokens.danger_icon);
        // Also while the party is lost: the engine comes back to the room by
        // itself, unless the room is given up.
        let leave = icon_target(&tokens, danger, Icon::Leave)
            .id("phone-strip-leave")
            .on_click(felt(&model, &window, Command::GiveUpRoom, Haptic::Light));

        let camera = camera_slot(
            &tokens,
            me.streams.camera.then(|| {
                let look = (tokens.control_lit, tokens.accent);
                let button = icon_target(&tokens, look, Icon::Camera).id("phone-strip-camera");
                switches(button, &model, &window, &me, !lost)
            }),
        );

        let row = Row::new()
            .size(FILL, FILL)
            .padding_left(if sees_camera { GAP } else { MARGIN })
            .padding_right(GAP)
            .spacing(MARGIN)
            .align_items(Alignment::Center)
            .child(room_button(&tokens, &navigation, &me, lost, picture))
            .child(
                Row::new()
                    .overflow_visible()
                    .child(camera)
                    .child(mic.named(msg::voice_mic())),
            )
            .child(leave.named(msg::voice_leave()));
        glass(&tokens.panel_reading, row)
            .id("phone-voice-strip")
            .width(FILL)
            .height(BAR_HEIGHT)
    }
}

/// Whether the party the user talks in, or is on the way to, is lost.
pub(super) fn is_lost(model: &ShellModel, me: &SelfState) -> bool {
    let room = me.room_ahead().or(me.room.as_ref());
    room.is_some_and(|room| {
        model
            .reconnecting()
            .is_some_and(|lost| lost.is_of(room.party_id))
    })
}

/// [`ShellModel::command`] with a tap of the device that the finger feels.
pub(super) fn felt(
    model: &ShellModel,
    window: &WindowHandle,
    command: Command,
    haptic: Haptic,
) -> impl Fn(MouseEvent) + Send + Sync + 'static {
    let (send, window) = (model.command(command), window.clone());
    move |event: MouseEvent| {
        window.haptic(haptic);
        send(event);
    }
}

/// Whether the user is heard in a room of the party in front.
fn speaks(model: &ShellModel, me: &SelfState) -> bool {
    model
        .voice_rooms()
        .iter()
        .flat_map(|room| &room.members)
        .any(|member| member.user == me.user && member.activity == RoomActivity::Speaking)
}

/// The user in the strip, and whether it is what their camera sees.
struct OwnPicture {
    shown: Stack,
    is_live: bool,
}

fn own_picture(tokens: &Tokens, model: &ShellModel, me: &SelfState) -> OwnPicture {
    let is_heard = me.going_into.is_none() && speaks(model, me);
    let live = live_picture(model, me);
    let is_live = live.is_some();
    let side = if is_live { TARGET } else { PICTURE };
    let place = Stack::new()
        .size(side, side)
        // The ring of who speaks hangs over the picture.
        .overflow_visible()
        .keeps_leaving();
    let shown = if let Some(live) = live {
        let picture = Stack::new()
            .id("phone-strip-own")
            .size(TARGET, TARGET)
            .rounded(RADIUS_CONTROL)
            .clip()
            .background(tokens.behind_video)
            .border_inside(
                SPEAKS,
                if is_heard {
                    tokens.accent
                } else {
                    clear(tokens.accent)
                },
            )
            .follows_state()
            .child(live);
        place.child(
            picture
                .entering(tokens.motion, Enter::Fade)
                .leaving(tokens.motion, Exit::Fade),
        )
    } else {
        let look = AvatarLook::plain(PICTURE).speaking(is_heard);
        place.child(avatar(tokens, &me.avatar, look))
    };
    OwnPicture { shown, is_live }
}

/// The place of `camera`, the button that turns it off, with the space after
/// it. When the button goes the place is gone at once, and it fades where it
/// was, over the words.
fn camera_slot(tokens: &Tokens, camera: Option<Button>) -> Row {
    let width = TARGET + MARGIN;
    let slot = Row::new()
        .width(if camera.is_some() { width } else { 0.0 })
        .height(TARGET)
        .justify(Justify::End)
        .overflow_visible()
        .keeps_leaving();
    let Some(camera) = camera else {
        return slot;
    };
    slot.child(
        Row::new()
            .key("camera")
            .width(width)
            .flex_shrink(0.0)
            .child(camera.named(msg::room_your_camera()))
            .entering(tokens.motion, Enter::Fade)
            .leaving(tokens.motion, Exit::Fade),
    )
}

/// The picture, where there is room for it, and the words: they open the room.
fn room_button(
    tokens: &Tokens,
    navigation: &Navigation,
    me: &SelfState,
    lost: bool,
    picture: Option<OwnPicture>,
) -> Button {
    let (color, place) = if lost {
        (tokens.idle, msg::phone_trying_again().to_owned())
    } else if let Some(notice) = VoiceNotice::of(me) {
        (notice.color(tokens), notice.words().to_owned())
    } else if me.streams.camera {
        (tokens.accent, msg::room_camera_on().to_owned())
    } else {
        (tokens.text_muted, me.place())
    };
    let mut button = control(tokens)
        .id("phone-strip-room")
        .flex(1.0)
        .height(FILL)
        .spacing(MARGIN)
        .align_items(Alignment::Center)
        // The ring of who speaks hangs over the picture.
        .overflow_visible()
        .rounded(RADIUS_CONTROL)
        .on_click(navigation.on_press(Navigation::open_own_room));
    if let Some(picture) = picture {
        button = button.child(picture.shown);
    }
    button.child(
        Column::new()
            .flex(1.0)
            .child(text(TextRole::BodyStrong, tokens.text, &me.name).id("phone-strip-name"))
            .child(text(TextRole::Caption, color, &place).id("phone-strip-place")),
    )
}

/// The microphone as it is: the caller says what a press does.
pub(super) fn mic_button(tokens: &Tokens, me: &SelfState) -> Button {
    let off = me.muted || me.server_muted;
    let button = if off {
        let danger = (tokens.control_danger, tokens.danger_icon);
        icon_target(tokens, danger, Icon::MicOff).class("off")
    } else {
        icon_target(tokens, (tokens.control, tokens.text), Icon::Mic)
    };
    button.switched(!off)
}
