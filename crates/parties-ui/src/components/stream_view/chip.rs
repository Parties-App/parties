//! The chip at the top left of a stream: who shares it, that it is live, and
//! its format.

use lurq::{
    components::{Rect, Row},
    layout::{Alignment, layout_kind::ShrinkLimit},
};

use super::on_picture::OnPicture;
use crate::{
    components::{
        avatar::{AvatarLook, avatar},
        surface::surfaced,
    },
    model::{RoomMember, RoomStream},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::{RADIUS_CHIP, RADIUS_CONTROL},
        typography::{fixed, text},
    },
};

/// What differs between the chip on a large picture and on a small one.
struct Look {
    padding: (f32, f32),
    spacing: f32,
    avatar: f32,
    radius: f32,
}

const LARGE: Look = Look {
    padding: (6.0, 10.0),
    spacing: 8.0,
    avatar: 22.0,
    radius: RADIUS_CONTROL,
};
const SMALL: Look = Look {
    padding: (4.0, 8.0),
    spacing: 6.0,
    avatar: 18.0,
    radius: RADIUS_CHIP,
};

/// The chip on a picture of the size of `on`. It is called `id`, and the name
/// in it `name_id`.
///
/// Where it has too little room, beside a diagnostics card or in a narrow
/// cell, the format goes, then the name ends in an ellipsis. On a small
/// picture it does not say that the stream is live.
pub(super) fn owner_chip(
    tokens: &Tokens,
    stream: &RoomStream,
    owner: Option<&RoomMember>,
    (on, id, name_id): (OnPicture, &str, &str),
) -> Row {
    let look = if on.is_large() { LARGE } else { SMALL };
    let mut chip = surfaced!(
        Row::new()
            .id(id)
            .height(on.sizes().chip)
            .padding_left(look.padding.0)
            .padding_right(look.padding.1)
            .spacing(look.spacing)
            .align_items(Alignment::Center),
        Surface {
            radius: look.radius,
            ..tokens.overlay_chip
        }
    );
    if let Some(owner) = owner {
        chip = chip
            .child(avatar(
                tokens,
                &owner.avatar,
                AvatarLook::plain(look.avatar),
            ))
            .child(text(TextRole::Label, tokens.text, &owner.name).id(name_id));
    }
    if on.is_large() {
        chip = chip.child(live(tokens));
    }
    chip.child(
        fixed(TextRole::Code, tokens.text_secondary, &stream.quality)
            .flex_shrink(1.0)
            .shrink_order(-1)
            .shrink_limit(ShrinkLimit::Drop),
    )
    .flex_shrink(1.0)
    .shrink_limit(ShrinkLimit::Content)
}

fn live(tokens: &Tokens) -> Row {
    Row::new()
        .height(20.0)
        .padding_horizontal(7.0)
        .spacing(5.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .background(tokens.accent)
        .flex_shrink(1.0)
        .shrink_order(1)
        .shrink_limit(ShrinkLimit::Drop)
        .child(
            Rect::new(6.0, 6.0)
                .rounded(3.0)
                .background(tokens.on_accent),
        )
        .child(fixed(
            TextRole::CaptionStrong,
            tokens.on_accent,
            msg::common_live(),
        ))
}
