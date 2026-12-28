//! The sheet of a member: how loud they are for the user, and what the user
//! may do to them.

mod music;

use lurq::{
    app::window::WindowHandle,
    components::{Button, Column, Row},
    core::Signal,
    layout::Alignment,
    node::Element,
};

use self::music::MusicVolume;
use super::{
    buttons::{able, wide_button},
    connection_lost::lost_in_front,
    frame::{Frame, MARGIN},
    setting_rows::{ruled, switch_row, takes_away},
    sheet_parts::{SPACE, group_row, grouped, leads_on, sheet_over},
    slider::{deaf_slider, slider_that, tick_unchanged},
};
use crate::{
    commands::{AdminCommand, Command, ReportCommand},
    components::{
        avatar::{AvatarLook, avatar},
        control::Said,
        icon::Icon,
        surface::{FILL, surfaced},
    },
    model::{MusicHeard, Presence, ProfileCard, ReportSubject},
    msg,
    theme::{
        Animated, Surface, TextRole, Tokens,
        tokens::RADIUS_BLOCK,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

const PICTURE: f32 = 72.0;
/// Width of the ring around it while they speak.
const RING: f32 = 3.0;
/// Height of what a moderator may do.
const ACT: f32 = 56.0;

/// What of a member is seen from here, besides their card.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    pub(super) card: ProfileCard,
    /// The name of the highest role they hold.
    pub(super) role: Option<String>,
    pub(super) speaks: bool,
    /// How the user hears the music they share, while the user does.
    pub(super) music: Option<MusicHeard>,
}

impl Shown {
    /// The member whose card is open.
    pub(super) fn of(model: &ShellModel) -> Option<Self> {
        let card = model.profile_card()?;
        Some(Self {
            role: card.role.and_then(|role| model.role_name(role)),
            speaks: model.with_members(|members| members.speaks(card.user)),
            music: (model.hears_music_of(card.user)).then(|| model.music_heard(card.user)),
            card,
        })
    }
}

/// How loud a member is, for the slider of one sheet and the finger on it.
#[derive(Clone)]
struct Volume {
    value: Signal<i32>,
    is_held: Signal<bool>,
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            value: Signal::new(0),
            is_held: Signal::new(false),
        }
    }
}

/// The sliders of one sheet. Every sheet has its own: the toolkit lets a finger
/// that holds a slider go on with whatever slider has the same value.
#[derive(Clone, Default)]
pub(super) struct Volumes {
    voice: Volume,
    music: MusicVolume,
}

impl Volumes {
    /// Goes on with the sheet as it is `shown` now.
    pub(super) fn follow(&mut self, shown: &Shown) {
        self.music.follow(shown.music.is_some());
    }
}

/// `is_up` is whether the state is still at this member: the finger that is on
/// a slider of a sheet on its way out sets nothing.
pub(super) fn member_sheet(
    tokens: &Tokens,
    frame: &Frame,
    model: &ShellModel,
    window: &WindowHandle,
    shown: &Shown,
    (volumes, is_up): (&Volumes, bool),
) -> Column {
    let card = &shown.card;
    // A party of today's protocol does not tell it.
    let has_key = !card.fingerprint.is_empty();
    let is_head_last = card.is_self && !has_key;
    // The ring hangs over the head: the room for it is there also while they
    // are silent, so that the sheet does not move with their voice.
    let hangs = if is_head_last { RING } else { 0.0 };
    // The music goes while the rest stays: it fades over what takes its place.
    let content = sheet_over(frame, hangs).id("phone-member").keeps_leaving();
    let mut content = content.child(who(tokens, shown).key("who"));
    if !card.is_self {
        let volume = volume(tokens, model, window, card, (&volumes.voice, is_up));
        content = content
            .child(volume.key("volume"))
            .child(mute(tokens, model, card.muted_for_me).key("mute"));
        if let Some(heard) = &shown.music {
            let music = volumes.music.row(tokens, model, window, heard, is_up);
            content = content.child(music.key(volumes.music.key()));
        }
        let can_act = lost_in_front(model).is_none();
        if model.party().access.reports_member(card.is_self) {
            let row = grouped(tokens, [report(tokens, model, card, can_act)]);
            content = content.child(row.key("report"));
        }
        let acts = acts(tokens, model, card, can_act);
        if !acts.is_empty() {
            let group = surfaced!(
                ruled(tokens, acts).id("phone-member-acts"),
                Surface {
                    radius: RADIUS_BLOCK,
                    ..tokens.control
                }
            );
            content = content.child(group.key("acts"));
        }
    }
    if has_key {
        let key = Column::new()
            .width(FILL)
            .spacing(2.0)
            .child(text(
                TextRole::Control,
                tokens.text_muted,
                msg::member_key(),
            ))
            .child(
                paragraph(TextRole::Code, tokens.text_secondary, &card.fingerprint)
                    .id("phone-member-key")
                    .width(FILL),
            );
        content = content.child(key.key("key"));
    }
    content
}

fn who(tokens: &Tokens, shown: &Shown) -> Row {
    let card = &shown.card;
    let look = AvatarLook::plain(PICTURE)
        .presence(card.presence)
        .speaking(shown.speaks)
        .ring(RING)
        .dimmed(card.presence == Presence::Offline);
    let status = match &shown.role {
        Some(role) => msg::common_list_next(role, &card.status),
        None => card.status.clone(),
    };
    let words = Column::new()
        .flex(1.0)
        .spacing(2.0)
        .child(text(TextRole::HeadingLarge, tokens.text, &card.name).id("phone-member-name"))
        .child(
            paragraph(TextRole::Control, tokens.text_secondary, &status)
                .id("phone-member-status")
                .width(FILL),
        );
    Row::new()
        .width(FILL)
        .spacing(SPACE)
        .align_items(Alignment::Center)
        // The ring of who speaks hangs over the picture.
        .overflow_visible()
        .child(avatar(tokens, &card.avatar, look))
        .child(words)
}

/// How loud they are for the user. A finger feels where they are as loud as
/// they come.
fn volume(
    tokens: &Tokens,
    model: &ShellModel,
    window: &WindowHandle,
    card: &ProfileCard,
    (loud, is_up): (&Volume, bool),
) -> Column {
    let (window, set, sets) = (
        window.clone(),
        loud.value.clone(),
        model.card_volume_signal(),
    );
    if is_up && loud.value.get_untracked() != card.volume {
        loud.value.set(card.volume);
    }
    let volume = slider_that(
        tokens,
        ("phone-member-volume", msg::member_volume()),
        (loud.value.clone(), (0, ProfileCard::VOLUME_MAX)),
        &msg::common_percent(card.volume),
        &loud.is_held,
        move |volume| {
            if !is_up {
                return;
            }
            sets.set(set.get_untracked());
            tick_unchanged(&window, volume);
        },
    );
    if card.muted_for_me {
        deaf_slider(volume)
    } else {
        volume
    }
}

fn mute(tokens: &Tokens, model: &ShellModel, is_muted: bool) -> Button {
    let (look, label) = if is_muted {
        (
            (tokens.control_danger, tokens.danger_label),
            msg::member_muted_for_me(),
        )
    } else {
        ((tokens.control, tokens.text), msg::member_mute_for_me())
    };
    wide_button(tokens, look, Some(Icon::SpeakerOff), label)
        .switched(is_muted)
        .id("phone-member-mute")
        .on_click(model.command(Command::SetMutedForMe(!is_muted)))
}

/// Tells the administrators about them: the sheet of that takes the place of
/// this one.
fn report(tokens: &Tokens, model: &ShellModel, card: &ProfileCard, can_act: bool) -> Button {
    let sign = Some((Icon::Report, tokens.text_secondary));
    let row = group_row(tokens, sign, tokens.text, msg::member_report());
    // The signs of the group under it begin there.
    let row = row.padding_horizontal(MARGIN);
    let row = leads_on(tokens, row, None).id("phone-member-report");
    let ask = ReportCommand::Ask(ReportSubject::Member(card.user));
    able(row, can_act, model.command(Command::Reports(ask)))
}

/// What the user may do to them, which the party has to hear: `can_act` is
/// whether it does.
fn acts(tokens: &Tokens, model: &ShellModel, card: &ProfileCard, can_act: bool) -> Vec<Element> {
    let mut acts = Vec::new();
    let is_muted = card.server_muted;
    if card.actions.mute {
        let name = (msg::member_server_mute(), None);
        let row = switch_row(tokens, Some(Icon::MicOff), name, is_muted, ACT)
            .id("phone-member-server-mute")
            .rounded(RADIUS_BLOCK);
        let mutes = AdminCommand::SetServerMute(card.user, !is_muted);
        acts.push(able(row, can_act, model.admin(mutes)).into());
    }
    // Both ask first: the question takes the place of this sheet.
    if card.actions.kick {
        let kicks = AdminCommand::KickMember(card.user);
        let row = takes_away(tokens, (Icon::Kick, msg::member_kick()), ACT);
        let row = row.id("phone-member-kick");
        acts.push(able(row, can_act, model.admin(kicks)).into());
    }
    if card.actions.ban {
        let bans = AdminCommand::BanMember(card.user);
        let row = takes_away(tokens, (Icon::Ban, msg::member_ban()), ACT);
        let row = row.id("phone-member-ban");
        acts.push(able(row, can_act, model.admin(bans)).into());
    }
    acts
}
