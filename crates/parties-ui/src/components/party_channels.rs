//! The Channels page of the party settings: the rooms and channels in their
//! order, the settings of one of them, and what it allows or denies each
//! role, permission by permission.

use lurq::{
    components::{Button, Column, Rect, Row, Spacer, Stack},
    layout::{Alignment, layout_kind::Justify},
    node::{Element, padding::Padding},
};

use super::{
    avatar::{AvatarLook, avatar},
    beside,
    control::{Grouped, InGrid, Named, Role as Kind, Said, control, grid, grid_row, still},
    enter_does,
    icon::{Icon, icon},
    icon_button,
    list_popup::opens_list,
    party_roles::{COLUMN_GAP, column_height, permission_line, section_head},
    party_settings::{Tall, list_field, role_color},
    settings_voice::field_label,
    split,
    surface::{FILL, glass, surfaced},
};
use crate::{
    commands::{AdminCommand, Command},
    model::{
        AdminChannel, ChannelOverride, ChannelSettings, EffectiveCheck, ListField, OverrideState,
        PartyAdmin, Role, RoleKind, TextChannel, VoiceRoom,
        permission_copy::{
            PermissionCopy, PermissionSection, TEXT_CHANNEL_COLUMNS, VOICE_ROOM_COLUMNS,
            channel_entries,
        },
    },
    msg,
    theme::{
        Animated, Surface, TextRole, Tokens,
        metrics::PANEL_GAP,
        motion,
        tokens::RADIUS_CHIP,
        typography::{fixed, paragraph, text, text_input},
    },
    view_model::ShellModel,
};

mod overrides;

use self::overrides::overrides_card;

/// Width of the card with the list of channels.
const LIST_WIDTH: f32 = 300.0;
const ROW_INSET: f32 = 18.0;
const TEXT_INSET: f32 = 28.0;
/// Height of a channel and of the button of the list.
const ROW: f32 = 36.0;
const FIELD: f32 = 44.0;
/// Height of the editor card.
const EDITOR: f32 = 154.0;

/// The page: the list on the left, the channel and its overrides on the
/// right.
pub(crate) fn page(
    tokens: &Tokens,
    model: &ShellModel,
    admin: &PartyAdmin,
    rooms: &[VoiceRoom],
    channels: &[TextChannel],
) -> Element {
    beside(
        tokens,
        PANEL_GAP,
        list_card(tokens, model, &admin.channels, rooms, channels),
        Column::new()
            .spacing(PANEL_GAP)
            .child(editor_card(tokens, model, &admin.channels))
            .child(overrides_card(tokens, model, admin)),
        true,
    )
}

// --- The list ---

fn channel_row(
    tokens: &Tokens,
    model: &ShellModel,
    channel: AdminChannel,
    name: &str,
    current: bool,
) -> Button {
    let (glyph, id) = match channel {
        AdminChannel::Voice(room) => (Icon::Speaker, format!("admin-room-{}", room.0)),
        AdminChannel::Text(text) => (Icon::Hash, format!("admin-channel-{}", text.0)),
    };
    let (icon_color, name_color) = if current {
        (tokens.accent, tokens.text)
    } else {
        (tokens.text_muted, tokens.text_secondary)
    };
    let row = control(tokens)
        .role(Kind::Choice)
        .chosen(current)
        .id(id)
        .width(FILL)
        .height(ROW)
        .padding_horizontal(10.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .on_click(model.admin(AdminCommand::SelectAdminChannel(channel)))
        .child(icon(glyph, 16.0, icon_color))
        .child(text(TextRole::Label, name_color, name));
    let row = row.selectable(current, tokens.row_selected, tokens.row_hover.fill);
    if current { row.class("current") } else { row }
}

/// The heading of a kind of channel, with the button that adds one.
fn group_head(tokens: &Tokens, model: &ShellModel, title: &str, voice: bool) -> Row {
    Row::new()
        .width(FILL)
        .height(24.0)
        .padding_custom(Padding::new().left(TEXT_INSET - ROW_INSET).right(5.0))
        .align_items(Alignment::Center)
        .child(text(TextRole::Control, tokens.text_muted, title))
        .child(Spacer::new().flex(1.0))
        .child(
            icon_button(
                tokens,
                Icon::Plus,
                14.0,
                tokens.text_muted,
                (24.0, 24.0),
                RADIUS_CHIP,
                tokens.row_hover.fill,
            )
            .id(if voice {
                "admin-add-room"
            } else {
                "admin-add-channel"
            })
            .on_click(model.command(Command::AskCreateChannel { voice }))
            .named(if voice {
                msg::control_add_room()
            } else {
                msg::control_add_channel()
            }),
        )
}

/// "Channels": every voice room and text channel, and the one in the
/// editor.
fn list_card(
    tokens: &Tokens,
    model: &ShellModel,
    settings: &ChannelSettings,
    rooms: &[VoiceRoom],
    channels: &[TextChannel],
) -> Stack {
    let hover = tokens.control_hover.fill;
    let mut list = Tall::new()
        .push(
            Row::new()
                .width(FILL)
                .height(20.0)
                .padding_horizontal(TEXT_INSET - ROW_INSET)
                .spacing(10.0)
                .align_items(Alignment::Center)
                .child(text(
                    TextRole::HeadingPage,
                    tokens.text,
                    msg::admin_channels(),
                ))
                .child(
                    text(
                        TextRole::Detail,
                        tokens.text_muted,
                        &(rooms.len() + channels.len()).to_string(),
                    )
                    .id("admin-channel-count"),
                ),
            20.0,
        )
        .gap(12.0)
        .push(
            group_head(tokens, model, msg::admin_voice_rooms(), true),
            24.0,
        );
    let mut group = Tall::new();
    for room in rooms {
        let channel = AdminChannel::Voice(room.id);
        group = group.gap(2.0).push(
            channel_row(
                tokens,
                model,
                channel,
                &room.name,
                settings.selected == channel,
            ),
            ROW,
        );
    }
    list = list.group(group).gap(12.0).push(
        group_head(tokens, model, msg::admin_text_channels(), false),
        24.0,
    );
    let mut group = Tall::new();
    for entry in channels {
        let channel = AdminChannel::Text(entry.id);
        group = group.gap(2.0).push(
            channel_row(
                tokens,
                model,
                channel,
                &entry.name,
                settings.selected == channel,
            ),
            ROW,
        );
    }
    list = list
        .group(group)
        .gap(14.0)
        .push(
            surfaced!(
                control(tokens)
                    .id("admin-new-channel")
                    .width(FILL)
                    .height(ROW)
                    .spacing(8.0)
                    .align_items(Alignment::Center)
                    .justify(Justify::Center)
                    .hover_tint(hover)
                    // The dialog asks for one kind: this button makes a text
                    // channel, the "+" of a heading its own kind.
                    .on_click(model.command(Command::AskCreateChannel { voice: false })),
                tokens.control
            )
            .child(icon(Icon::Plus, 14.0, tokens.text))
            .child(text(TextRole::Label, tokens.text, msg::admin_new_channel())),
            ROW,
        )
        .gap(20.0)
        .push(
            Row::new()
                .width(FILL)
                .min_height(32.0)
                .padding_horizontal(TEXT_INSET - ROW_INSET)
                .child(
                    paragraph(
                        TextRole::Caption,
                        tokens.text_muted,
                        msg::admin_channels_hint(),
                    )
                    .width(FILL),
                ),
            32.0,
        );

    let (column, _) = list.finish();
    glass(
        &tokens.panel_reading,
        column.padding_custom(
            Padding::new()
                .top(TEXT_INSET)
                .right(ROW_INSET)
                .bottom(TEXT_INSET)
                .left(ROW_INSET),
        ),
    )
    .id("admin-channels")
    .width(LIST_WIDTH)
}

// --- The channel ---

/// A text field of the editor: Enter takes the fields as the channel's.
fn field(
    tokens: &Tokens,
    model: &ShellModel,
    (id, label): (&'static str, &str),
    value: lurq::core::Signal<String>,
    placeholder: &str,
) -> Row {
    let commit = model.clone();
    surfaced!(
        Row::new()
            .id(id)
            .width(FILL)
            .height(FIELD)
            .padding_horizontal(12.0)
            .align_items(Alignment::Center),
        tokens.field
    )
    .child(enter_does(
        text_input(TextRole::Body, tokens.text, tokens.text_muted, value)
            .id(format!("{id}-input"))
            .called(label)
            .placeholder(placeholder)
            .caret_color(tokens.accent)
            .selection_color(tokens.accent_line)
            .flex(1.0),
        move || commit.dispatch(Command::Admin(AdminCommand::CommitChannel)),
    ))
}

fn labelled(tokens: &Tokens, label: &str, control: impl Into<Element>) -> Column {
    Column::new()
        .child(field_label(tokens, label))
        .child(Spacer::new().height(9.0))
        .child(control)
}

/// The name of the channel and what can be set for it.
fn editor_card(tokens: &Tokens, model: &ShellModel, settings: &ChannelSettings) -> Stack {
    let voice = matches!(settings.selected, AdminChannel::Voice(_));
    let (glyph, kind) = if voice {
        (Icon::Speaker, msg::admin_voice_room())
    } else {
        (Icon::Hash, msg::admin_text_channel())
    };
    let texts = model.admin_texts();

    let mut head = Row::new()
        .width(FILL)
        .height(22.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .child(icon(glyph, 18.0, tokens.accent))
        .child(text(TextRole::HeadingPage, tokens.text, &settings.name).id("admin-channel-title"))
        .child(
            surfaced!(
                Row::new()
                    .id("admin-channel-kind")
                    .height(20.0)
                    .padding_horizontal(8.0)
                    .align_items(Alignment::Center),
                Surface {
                    radius: 6.0,
                    ..tokens.control
                }
            )
            .child(text(TextRole::Micro, tokens.text_secondary, kind)),
        )
        .child(Spacer::new().flex(1.0));
    if voice {
        let people = msg::admin_people_now(settings.people_now);
        head = head
            .child(icon(Icon::Members, 14.0, tokens.text_muted))
            .child(text(TextRole::Caption, tokens.text_muted, &people));
    }

    let mut fields = Row::new()
        .width(FILL)
        .spacing(PANEL_GAP)
        .child(
            labelled(
                tokens,
                msg::admin_channel_name(),
                field(
                    tokens,
                    model,
                    ("admin-channel-name", msg::admin_channel_name()),
                    texts.channel_name.clone(),
                    msg::admin_channel_name_placeholder(),
                ),
            )
            .width(180.0),
        )
        .child(
            labelled(
                tokens,
                msg::admin_channel_topic(),
                field(
                    tokens,
                    model,
                    ("admin-channel-topic", msg::admin_channel_topic()),
                    texts.channel_topic.clone(),
                    msg::admin_channel_topic_placeholder(),
                ),
            )
            .flex(1.0),
        );
    if voice {
        fields = fields.child(
            labelled(
                tokens,
                msg::admin_channel_limit(),
                opens_list(
                    model,
                    ListField::ChannelUserLimit,
                    list_field(tokens, "admin-channel-limit", None, &settings.user_limit),
                )
                .called(msg::admin_channel_limit())
                .width(FILL)
                .height(FIELD),
            )
            .width(140.0),
        );
    }

    glass(
        &tokens.panel_reading,
        Column::new()
            .width(FILL)
            .min_height(EDITOR)
            .padding_custom(
                Padding::new()
                    .top(24.0)
                    .right(TEXT_INSET)
                    .bottom(23.0)
                    .left(TEXT_INSET),
            )
            .child(head)
            .child(Spacer::new().height(16.0))
            .child(fields),
    )
    .id("admin-channel-editor")
    .width(FILL)
}
