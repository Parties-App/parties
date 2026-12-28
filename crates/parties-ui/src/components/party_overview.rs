//! The Overview page of the party settings: the numbers of the party, its
//! Profile card ([`party_profile`]), and where it is and who may join.

use lurq::{
    components::{Button, Column, Rect, Row, Spacer, Stack},
    layout::Alignment,
    node::{Element, dimension::Dimension, padding::Padding},
};

use super::{
    control::{Named, Said},
    icon::{Icon, icon},
    icon_button,
    list_popup::opens_list,
    party_profile,
    party_settings::{FIELD, TALL_ROW, divider, list_field, setting},
    settings::card,
    split,
    surface::{FILL, glass, surfaced},
};
use crate::{
    commands::AdminCommand,
    model::{ListField, PartyAdmin, PartyStats},
    msg,
    theme::{
        TextRole, Tokens,
        metrics::PANEL_GAP,
        tokens::RADIUS_CONTROL,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// Height of a tile of numbers.
const STAT_TILE: f32 = 76.0;
/// Height of a setting on the Access card that is two lines of text.
const ROW: f32 = 36.0;
/// Width of a list at the end of a setting.
const LIST_WIDTH: f32 = 220.0;
/// Space above and below the hairline between two settings.
const DIVIDER_GAP: (f32, f32) = (15.0, 16.0);

/// Puts the page into `content`.
pub(super) fn page(
    tokens: &Tokens,
    model: &ShellModel,
    admin: &PartyAdmin,
    content: Column,
) -> Column {
    content.child(stat_tiles(tokens, &admin.stats)).child(split(
        tokens,
        PANEL_GAP,
        [
            Column::new().child(party_profile::card(tokens, model, admin, OVERVIEW_BODY)),
            Column::new().child(access_card(tokens, model, admin)),
        ],
    ))
}

/// One tile of numbers: what it counts, the number, and a line about it.
fn stat_tile(
    tokens: &Tokens,
    id: &'static str,
    label: impl Into<Element>,
    name: &str,
    value: &str,
    detail: impl Into<Element>,
) -> Stack {
    glass(
        &tokens.panel_reading,
        Column::new()
            .width(FILL)
            .height(FILL)
            .padding_custom(Padding::new().top(14.0).right(18.0).bottom(10.0).left(18.0))
            .spacing(6.0)
            .child(
                Row::new()
                    .height(16.0)
                    .spacing(8.0)
                    .align_items(Alignment::Center)
                    .child(label)
                    .child(text(TextRole::Control, tokens.text_secondary, name)),
            )
            .child(
                Row::new()
                    .width(FILL)
                    .min_height(30.0)
                    .spacing(10.0)
                    .align_items(Alignment::Center)
                    .child(text(TextRole::HeadingLarge, tokens.text, value))
                    .child(detail),
            ),
    )
    .id(id)
    .flex(1.0)
    .min_height(STAT_TILE)
}

/// The four tiles at the top of Overview: in one row, or two to a row
/// where the window is narrow.
fn stat_tiles(tokens: &Tokens, stats: &PartyStats) -> Column {
    let line =
        |content: String| paragraph(TextRole::Caption, tokens.text_muted, &content).flex(1.0);
    let glyph = |glyph: Icon| -> Element { icon(glyph, 14.0, tokens.text_secondary).into() };
    let storage: Element = Row::new()
        .flex(1.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .child(text(
            TextRole::Caption,
            tokens.text_muted,
            &msg::party_stat_storage_total(&stats.storage_total),
        ))
        .child(
            Row::new()
                .id("party-storage-bar")
                .flex(1.0)
                .height(4.0)
                .rounded(2.0)
                .clip()
                .background(tokens.switch_track)
                .child(
                    Rect::new(
                        Dimension::Pct(stats.storage_fraction.clamp(0.0, 1.0) * 100.0),
                        4.0,
                    )
                    .id("party-storage-used")
                    .rounded(2.0)
                    .background(tokens.accent),
                ),
        )
        .into();
    let tiles = [
        stat_tile(
            tokens,
            "party-stat-members",
            glyph(Icon::Members),
            msg::party_stat_members(),
            &stats.members.to_string(),
            line(msg::party_stat_members_new(stats.joined_this_month)),
        ),
        stat_tile(
            tokens,
            "party-stat-online",
            Rect::new(8.0, 8.0).rounded(4.0).background(tokens.online),
            msg::party_stat_online(),
            &stats.online.to_string(),
            line(msg::party_stat_online_voice(stats.in_voice)),
        ),
        stat_tile(
            tokens,
            "party-stat-rooms",
            glyph(Icon::Speaker),
            msg::channels_voice_rooms(),
            &stats.voice_rooms.to_string(),
            line(msg::party_stat_rooms_used(
                stats.voice_rooms_in_use,
                stats.text_channels,
            )),
        ),
        stat_tile(
            tokens,
            "party-stat-storage",
            glyph(Icon::Storage),
            msg::party_stat_storage(),
            &stats.storage_used,
            storage,
        ),
    ];
    let per_row = if tokens.fit.narrow { 2 } else { 4 };
    let mut rows = Column::new().width(FILL).spacing(PANEL_GAP);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let row = Row::new().width(FILL).align_items(Alignment::Stretch);
        let mut row = row.spacing(PANEL_GAP);
        for tile in tiles.by_ref().take(per_row) {
            row = row.child(tile);
        }
        rows = rows.child(row);
    }
    rows
}

/// Two settings, and the line between them.
const DIVIDER: f32 = DIVIDER_GAP.0 + 1.0 + DIVIDER_GAP.1;
const ACCESS_BODY: f32 =
    ROW + DIVIDER + ROW + 12.0 + FIELD + DIVIDER + TALL_ROW + DIVIDER + TALL_ROW;
/// The two cards of Overview stand side by side and end together.
const OVERVIEW_BODY: f32 = party_profile::BODY.max(ACCESS_BODY);

/// A square button that copies what stands next to it.
fn copy_button(tokens: &Tokens, id: &'static str, side: f32) -> Button {
    surfaced!(
        icon_button(
            tokens,
            Icon::Copy,
            15.0,
            tokens.text,
            (side, side),
            RADIUS_CONTROL,
            tokens.control_hover.fill,
        )
        .id(id),
        tokens.control
    )
}

/// "Access": where the party is, its key, and who may join.
fn access_card(tokens: &Tokens, model: &ShellModel, admin: &PartyAdmin) -> Stack {
    let address = Row::new()
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(text(TextRole::CodeBody, tokens.text, &admin.address).id("party-address"))
        .child(
            copy_button(tokens, "party-copy-address", 32.0)
                .on_click(model.admin(AdminCommand::CopyPartyAddress))
                .named(msg::party_menu_copy_address()),
        );
    let fingerprint = Row::new()
        .width(FILL)
        .spacing(8.0)
        .child(
            surfaced!(
                Row::new()
                    .flex(1.0)
                    .height(FIELD)
                    .padding_horizontal(13.0)
                    .align_items(Alignment::Center),
                tokens.field
            )
            .child(
                text(TextRole::CodeLarge, tokens.text, &admin.fingerprint).id("party-fingerprint"),
            ),
        )
        .child(
            copy_button(tokens, "party-copy-key", FIELD)
                .on_click(model.admin(AdminCommand::CopyPartyKey))
                .named(msg::control_copy_fingerprint()),
        );
    let join_policy = opens_list(
        model,
        ListField::JoinPolicy,
        list_field(tokens, "party-join-policy", None, admin.join_policy.label()),
    )
    .called(msg::party_join_policy())
    .min_width(LIST_WIDTH);
    let default_channel = opens_list(
        model,
        ListField::DefaultChannel,
        list_field(
            tokens,
            "party-default-channel",
            Some(Icon::Hash),
            &admin.default_channel,
        ),
    )
    .called(msg::party_join_channel())
    .width(LIST_WIDTH);

    card(
        tokens,
        "party-access",
        msg::party_access(),
        None,
        None,
        OVERVIEW_BODY,
        Column::new()
            .width(FILL)
            .child(setting(
                tokens,
                (msg::party_address(), msg::party_address_hint()),
                address,
                ROW,
            ))
            .child(divider(tokens, DIVIDER_GAP))
            .child(setting(
                tokens,
                (msg::party_key(), msg::party_key_hint()),
                Spacer::new(),
                ROW,
            ))
            .child(Spacer::new().height(12.0))
            .child(fingerprint)
            .child(divider(tokens, DIVIDER_GAP))
            .child(setting(
                tokens,
                (msg::party_join_policy(), admin.join_policy.hint()),
                join_policy,
                TALL_ROW,
            ))
            .child(divider(tokens, DIVIDER_GAP))
            .child(setting(
                tokens,
                (msg::party_join_channel(), msg::party_join_channel_hint()),
                default_channel,
                TALL_ROW,
            )),
    )
}
