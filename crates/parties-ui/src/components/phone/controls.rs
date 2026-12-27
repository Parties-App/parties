//! What the user does in a voice room: the microphone, the sound, and the way
//! out. The row stands in the place of the voice strip while the room is in
//! front.

use lurq::{
    app::{component::Component, ctx::Ctx, window::Haptic},
    components::{Button, Column, Row},
    layout::{Alignment, layout_kind::Justify, text_style::TextAlign},
    node::{Element, color::Color},
};

use super::{
    buttons::deaf,
    frame::{BAR_HEIGHT, GAP, ICON},
    just_came::Lately,
    navigation::Navigation,
    own_camera::switches,
    sound_ways,
    voice_notice::VoiceNotice,
    voice_strip::{felt, is_lost},
};
use crate::{
    commands::Command,
    components::{
        control::{Said, control},
        icon::{Icon, icon},
        surface::{FILL, surfaced},
        tokens,
    },
    model::SelfState,
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{paragraph, text},
    },
};

/// Height of the line that says a moderator holds something off, where it
/// takes one line.
pub(super) const HELD: f32 = 16.0;

/// Something of the user that is on or off, and what turns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Switched {
    Mic,
    Sound,
}

impl Switched {
    pub(super) const fn is_on(self, me: &SelfState) -> bool {
        match self {
            Self::Mic => !me.muted && !me.server_muted,
            Self::Sound => !me.deafened && !me.server_deafened,
        }
    }

    /// Whether a moderator holds it off.
    pub(super) const fn is_held(self, me: &SelfState) -> bool {
        match self {
            Self::Mic => me.server_muted,
            Self::Sound => me.server_deafened,
        }
    }

    pub(super) fn icon(self, me: &SelfState) -> Icon {
        match (self, self.is_on(me)) {
            (Self::Mic, true) => Icon::Mic,
            (Self::Mic, false) => Icon::MicOff,
            (Self::Sound, true) => sound_ways::icon_now(me),
            (Self::Sound, false) => Icon::SpeakerOff,
        }
    }

    pub(super) const fn command(self) -> Command {
        match self {
            Self::Mic => Command::ToggleMute,
            Self::Sound => Command::ToggleDeafen,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Mic => msg::voice_mic(),
            Self::Sound => msg::voice_sound(),
        }
    }
}

/// The row of the controls.
pub(super) struct Controls {
    /// The camera went off only just now.
    camera_off: Lately,
}

impl Component for Controls {
    type Props = Navigation;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            camera_off: Lately::new(ctx),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let window = ctx.window();
        let model = ctx.props::<Navigation>().model().clone();
        let me = model.me();
        let lost = is_lost(&model, &me);
        let off = (tokens.control_danger, tokens.danger_label);
        let plain = (tokens.control, tokens.text);
        // One that is lit says that the user is heard.
        let is_heard = VoiceNotice::of(&me).is_none();
        let mut row = Row::new()
            .id("phone-controls")
            .width(FILL)
            .height(BAR_HEIGHT)
            .spacing(GAP);
        for what in [Switched::Mic, Switched::Sound] {
            let on = what.is_on(&me);
            let look = match (what, on) {
                (_, false) => off,
                (Switched::Mic, true) if is_heard => (tokens.control_lit, tokens.accent),
                (Switched::Mic | Switched::Sound, true) => plain,
            };
            let button = talk_button(&tokens, look, what.icon(&me), what.label())
                .id(match what {
                    Switched::Mic => "phone-mic",
                    Switched::Sound => "phone-sound",
                })
                .switched(on);
            let button = match what {
                Switched::Mic => button,
                Switched::Sound => button.called(&sound_ways::name_now(&me)),
            };
            row = row.child(if lost || what.is_held(&me) {
                deaf(button)
            } else {
                let act = felt(&model, &window, what.command(), Haptic::Selection);
                let button = button.on_click(act);
                match what {
                    Switched::Mic => button,
                    Switched::Sound => sound_ways::opens_ways(button, &model, &window, &me),
                }
            });
        }
        if model.sends_camera() {
            let look = if me.streams.camera {
                (tokens.control_lit, tokens.accent)
            } else {
                plain
            };
            let camera = talk_button(&tokens, look, Icon::Camera, msg::stream_camera())
                .id("phone-camera")
                .called(msg::room_your_camera());
            // On the way into a room there is nobody to send it to yet. One
            // that is on goes off all the same: the room before has it.
            let is_able = me.streams.camera || (!lost && me.going_into.is_none());
            // The second tap of two that turn it off does not begin anew.
            row = row.child(
                if self.camera_off.came_to_be(!me.streams.camera) && is_able {
                    camera.switched(false)
                } else {
                    switches(camera, &model, &window, &me, is_able)
                },
            );
        }
        let leave = talk_button(&tokens, off, Icon::Leave, msg::voice_leave()).id("phone-leave");
        // As on the strip.
        row.child(leave.on_click(felt(&model, &window, Command::GiveUpRoom, Haptic::Light)))
    }
}

fn talk_button(
    tokens: &Tokens,
    (surface, color): (Surface, Color),
    glyph: Icon,
    label: &str,
) -> Button {
    surfaced!(
        control(tokens).flex(1.0).height(FILL),
        Surface {
            radius: RADIUS_CONTROL,
            ..surface
        }
    )
    .child(
        Column::new()
            .size(FILL, FILL)
            .spacing(4.0)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(icon(glyph, ICON, color))
            .child(text(TextRole::Micro, color, label)),
    )
}

/// That a moderator holds the microphone or the sound off, for the place over
/// the controls.
pub(super) fn held_line(tokens: &Tokens, me: &SelfState) -> Option<Column> {
    let said = me.held_by_moderator()?;
    Some(
        Column::new().key("held").width(FILL).child(
            paragraph(TextRole::Caption, tokens.text_secondary, said)
                .id("phone-held")
                .width(FILL)
                .text_align(TextAlign::Center),
        ),
    )
}
