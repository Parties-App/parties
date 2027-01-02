//! The head of a voice room: its name, what it is about, and what can be
//! opened from there.

use lurq::{
    components::Row,
    layout::Alignment,
    node::{Element, border::Border, padding::Padding},
};

use super::super::{
    activities::{ActivitiesButton, ActivitiesButtonProps},
    chat_panel::{header_title, header_topic},
    control::{Grouped, Named, Said},
    icon::{Icon, icon},
    icon_button,
    surface::{FILL, surfaced},
};
use super::{HEADER, live_line::live_line};
use crate::{
    commands::Command,
    model::VoiceRoom,
    msg,
    theme::{Tokens, tokens::RADIUS_CONTROL},
    view_model::ShellModel,
};

/// Side of a button of the head.
const ACTION: f32 = 32.0;

/// `canvas`: the height under the head, which its menus hang over.
pub(super) fn header(tokens: &Tokens, model: &ShellModel, room: &VoiceRoom, canvas: f32) -> Row {
    let members_open = model.members_panel_open();
    let activities = model.offers_activities().then(|| {
        Element::component::<ActivitiesButton>(ActivitiesButtonProps {
            model: model.clone(),
            canvas,
        })
    });
    let action = |glyph: Icon| {
        icon_button(
            tokens,
            glyph,
            18.0,
            tokens.text_secondary,
            (ACTION, ACTION),
            RADIUS_CONTROL,
            tokens.row_hover.fill,
        )
    };
    let members = if members_open {
        surfaced!(
            icon_button(
                tokens,
                Icon::Members,
                18.0,
                tokens.text,
                (ACTION, ACTION),
                RADIUS_CONTROL,
                tokens.tile_on.fill,
            ),
            tokens.tile_on
        )
        .class("on")
    } else {
        action(Icon::Members)
    };

    Row::new()
        .id("room-header")
        .width(FILL)
        .height(HEADER)
        .padding_custom(Padding::new().right(10.0).left(18.0))
        .spacing(10.0)
        .align_items(Alignment::Center)
        .border_bottom(Border::inside(1.0, tokens.hairline))
        // As in the header of a chat: what names the room takes what the
        // buttons leave, the topic gives way before the name, and goes
        // where there is room for a few words of it only.
        .child(
            Row::new()
                .flex(1.0)
                .spacing(10.0)
                .align_items(Alignment::Center)
                .child(icon(Icon::Speaker, 18.0, tokens.text_muted))
                .child(header_title(tokens, "room-title", &room.name))
                .child(header_topic(
                    tokens,
                    "room-topic",
                    &live_line(room).unwrap_or_else(|| room.topic.clone()),
                )),
        )
        .child(
            Row::new()
                .spacing(4.0)
                .align_items(Alignment::Center)
                .arrows()
                .with_children(activities)
                .child(
                    action(Icon::Chat)
                        .id("room-chat")
                        .on_click(model.command(Command::ShowChat))
                        .named(msg::control_chat()),
                )
                .child(
                    members
                        .id("room-members")
                        .expanded(members_open)
                        .on_click(model.command(Command::ToggleMembersPanel))
                        .named(msg::control_members()),
                ),
        )
}
