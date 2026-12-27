//! The people on the page of the room, a tile for each, and a row for the
//! music somebody shares.

use lurq::{
    app::window::WindowHandle,
    components::{Button, Column, Row, Stack},
    layout::{Alignment, layout_kind::Justify},
    node::{Element, color::Color, padding::Padding},
};

use super::{
    buttons::icon_target,
    frame::{ICON, MARGIN},
    over_picture::{chip, part},
    own_camera::{live_picture, turn_on_tile},
    own_room::OwnRoom,
    rows::{activity_color, rests},
};
use crate::{
    commands::Command,
    components::{
        avatar::{AvatarLook, avatar},
        control::{Named, Said, control},
        icon::{Icon, icon},
        stream_picture::still_picture,
        surface::{FILL, surfaced},
    },
    model::{RoomActivity, RoomMember, RoomStream, SelfState},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens, tokens::RADIUS_BLOCK, typography::text,
    },
    view_model::ShellModel,
};

/// Height of a tile, and the least it is wide where more than three stand
/// beside each other.
pub(super) const TILE: f32 = 112.0;
const PICTURE: f32 = 56.0;
const SIGN: f32 = 16.0;
/// The chip with the name on what a camera sees: its height, and what it
/// keeps to the edges.
const NAME: f32 = 24.0;
const NAME_EDGE: f32 = 6.0;
/// Height of a row of music.
pub(super) const MUSIC: f32 = 56.0;

/// How many tiles stand beside each other in `width`: as many as fit, and no
/// fewer than `least`.
pub(super) fn columns(width: f32, least: usize) -> usize {
    (((width + MARGIN) / (TILE + MARGIN)) as usize).max(least)
}

/// The tile of `person`, `width` wide; `stop` is its number among those the
/// arrows go through.
pub(super) fn tile(
    tokens: &Tokens,
    model: &ShellModel,
    window: &WindowHandle,
    own: &OwnRoom,
    person: &RoomMember,
    (width, stop): (f32, usize),
) -> Element {
    let is_me = person.user == own.me;
    if is_me {
        let me = model.me();
        if me.streams.camera {
            return with_own_camera(tokens, model, window, person, (&me, width)).into();
        }
    }
    let camera = own.camera_of(person.user);
    let still = camera.and_then(still_picture);
    let content = match still {
        Some(still) => on_picture(tokens, still, (person, is_me), width),
        None => without_picture(tokens, (person, is_me), camera.is_some()),
    };
    if is_me {
        return own_tile(tokens, person).child(content).into();
    }
    let id = format!("phone-tile-{}", person.user.0);
    let surface = surface_of(tokens, person);
    let card = Command::ToggleProfileCard(person.user);
    let tile: Button = control(tokens).id(id).size(FILL, FILL).clip();
    let tile = surfaced!(tile, surface).follows_state().focus_row(stop);
    let tile = match camera.filter(|_| !own.is_ahead) {
        Some(camera) => tile
            .on_click(model.command(Command::WatchStream(camera.owner, camera.source)))
            .on_long_press(rests(model, window, card)),
        None => tile.on_click(model.command(card)),
    };
    tile.child(content).into()
}

/// The ground of a tile, which is lit while the person speaks.
fn surface_of(tokens: &Tokens, person: &RoomMember) -> Surface {
    Surface {
        radius: RADIUS_BLOCK,
        ..if person.activity == RoomActivity::Speaking {
            tokens.block_lit
        } else {
            tokens.control
        }
    }
}

/// The tile of the user, empty yet. It is no press target: nobody opens their
/// own card here. Its border is painted over what is in it, a picture too.
fn own_tile(tokens: &Tokens, person: &RoomMember) -> Stack {
    let tile = Stack::new()
        .id(format!("phone-tile-{}", person.user.0))
        .size(FILL, FILL)
        .clip()
        .keeps_leaving();
    surfaced!(tile, surface_of(tokens, person)).follows_state()
}

/// The tile of the user while their camera is on: what it sees, as soon as it
/// does.
fn with_own_camera(
    tokens: &Tokens,
    model: &ShellModel,
    window: &WindowHandle,
    person: &RoomMember,
    (me, width): (&SelfState, f32),
) -> Stack {
    let tile = own_tile(tokens, person);
    let Some(live) = live_picture(model, me) else {
        return tile.child(without_picture(tokens, (person, true), true));
    };
    let mut picture = on_picture(tokens, live.into(), (person, true), width);
    if let Some(turn) = turn_on_tile(tokens, model, window, me, width) {
        picture = picture.child(turn);
    }
    tile.child(
        picture
            .key("camera")
            .entering(tokens.motion, Enter::Fade)
            .leaving(tokens.motion, Exit::Fade),
    )
}

/// The round picture of somebody over their name, which says that their camera
/// `is_on` where there is nothing to see of it.
fn without_picture(tokens: &Tokens, (person, is_me): (&RoomMember, bool), is_on: bool) -> Stack {
    let sign = is_on.then_some((Icon::Camera, tokens.accent));
    Stack::new().size(FILL, FILL).child(
        Column::new()
            .size(FILL, FILL)
            .padding_horizontal(NAME_EDGE)
            .spacing(8.0)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(avatar(tokens, &person.avatar, AvatarLook::plain(PICTURE)))
            .child(name(tokens, person, is_me, sign)),
    )
}

/// What a camera sees over the whole tile, `width` wide, with the name on it.
fn on_picture(
    tokens: &Tokens,
    seen: Element,
    (person, is_me): (&RoomMember, bool),
    width: f32,
) -> Stack {
    let line = Row::new().size(FILL, FILL).child(
        chip(tokens, NAME, NAME_EDGE, 0.0)
            .id(format!("phone-tile-{}-chip", person.user.0))
            .flex_shrink(1.0)
            .child(name(tokens, person, is_me, None).flex_shrink(1.0)),
    );
    Stack::new().size(FILL, FILL).child(seen).child(part(
        "name",
        (NAME_EDGE, TILE - NAME_EDGE - NAME),
        (width - 2.0 * NAME_EDGE, NAME),
        line,
    ))
}

/// The name of somebody and the sign of what they do, or `sign` in its place.
fn name(tokens: &Tokens, person: &RoomMember, is_me: bool, sign: Option<(Icon, Color)>) -> Row {
    let color = if person.activity == RoomActivity::Speaking {
        tokens.text
    } else {
        tokens.text_body
    };
    let said = if is_me {
        msg::phone_you()
    } else {
        &person.name
    };
    let sign = sign.or_else(|| {
        let glyph = Icon::of_activity(person.activity)?;
        Some((glyph, activity_color(tokens, person.activity)))
    });
    let mut row = Row::new()
        .max_width(FILL)
        .spacing(4.0)
        .align_items(Alignment::Center)
        .child(
            text(TextRole::Control, color, said).id(format!("phone-tile-{}-name", person.user.0)),
        );
    if let Some((glyph, color)) = sign {
        row = row.child(icon(glyph, SIGN, color));
    }
    row
}

/// The music `owner` shares. The user turns it off for themselves, where they
/// hear it: not their own, and not in a room they are still on the way into.
pub(super) fn music(
    tokens: &Tokens,
    model: &ShellModel,
    music: &RoomStream,
    owner: &RoomMember,
    is_heard: bool,
) -> Row {
    let id = format!("phone-music-{}", owner.user.0);
    let words = Column::new()
        .flex(1.0)
        .child(text(TextRole::Label, tokens.text, &owner.name))
        .child(text(
            TextRole::Caption,
            tokens.text_muted,
            msg::room_sharing_music(),
        ));
    let row = surfaced!(
        Row::new().id(id.clone()).width(FILL).height(MUSIC),
        Surface {
            radius: RADIUS_BLOCK,
            ..tokens.control
        }
    )
    .padding_custom(Padding::new().right(4.0).left(MARGIN))
    .spacing(MARGIN)
    .align_items(Alignment::Center)
    .child(icon(Icon::Music, ICON, tokens.accent))
    .child(words);
    if !is_heard {
        return row;
    }
    let muted = model.music_heard(music.owner).muted;
    let (glyph, color) = if muted {
        (Icon::SpeakerOff, tokens.danger_icon)
    } else {
        (Icon::Speaker, tokens.text)
    };
    let button = icon_target(tokens, (tokens.control, color), glyph)
        .id(format!("{id}-mute"))
        .switched(!muted)
        .on_click(model.command(Command::SetMusicMuted(music.owner, !muted)));
    row.child(button.named(msg::control_mute_music()))
}
