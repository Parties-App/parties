//! The head of the left panel: the party in front, and the menu that hangs
//! from it.

use lurq::{
    components::{Column, Rect, Row, Stack},
    core::ElementRef,
    layout::Alignment,
    layout::layout_kind::Justify,
    node::{Element, padding::Padding},
};

use super::{
    avatar::party_picture,
    channel_list::{MENU_PADDING, MENU_ROW, MENU_RULE, menu_row},
    control::{Grouped, Named},
    icon::{Icon, icon},
    icon_button,
    open_reports::{Dot, open_count, with_dot},
    surface::{FILL, glass, surfaced},
};
use crate::{
    commands::{AdminCommand, Command},
    model::{PartyHeader, PartySettingsPage},
    msg,
    theme::{TextRole, Tokens, tokens::RADIUS_CONTROL, typography::text},
    view_model::ShellModel,
};

/// The menu: its width, and where it hangs from its button (to the right of
/// the button's right edge, below its bottom).
const MENU_WIDTH: f32 = 262.0;
pub(super) const MENU_OFFSET: (f32, f32) = (26.0, 16.0);
/// The dot at the corner of its button.
const DOT: Dot = Dot {
    left: 20.0,
    top: 0.0,
    side: 8.0,
};

/// The party in front, and the button of its menu.
pub(super) fn party_header(
    tokens: &Tokens,
    model: &ShellModel,
    party: &PartyHeader,
    menu: &ElementRef,
) -> Row {
    let mut name_row = Row::new()
        .spacing(6.0)
        .align_items(Alignment::Center)
        .child(text(TextRole::Title, tokens.text, &party.name));
    if party.locked {
        name_row = name_row.child(icon(Icon::Lock, 12.0, tokens.text_muted));
    }
    Row::new()
        .id("party-header")
        .width(FILL)
        .padding_custom(Padding::new().top(6.0).right(4.0).bottom(10.0).left(8.0))
        .spacing(10.0)
        .align_items(Alignment::Center)
        .child(
            surfaced!(
                Row::new()
                    .size(36.0, 36.0)
                    .align_items(Alignment::Center)
                    .justify(Justify::Center),
                tokens.tile_party
            )
            .child(match &party.picture {
                Some(picture) => party_picture(picture, 36.0, tokens.tile_party.radius)
                    .id("party-picture")
                    .into(),
                None => Element::from(icon(Icon::of_party(party.icon), 18.0, tokens.text)),
            }),
        )
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(name_row)
                .child(text(
                    TextRole::Caption,
                    tokens.text_muted,
                    &msg::channels_online(party.online, party.capacity),
                )),
        )
        .child(with_dot(
            tokens,
            party.access.open_reports,
            DOT,
            icon_button(
                tokens,
                Icon::More,
                18.0,
                tokens.text_muted,
                (28.0, 28.0),
                RADIUS_CONTROL,
                tokens.row_hover.fill,
            )
            .id("party-menu")
            .ref_element(menu.clone())
            .on_click(model.command(Command::TogglePartyMenu))
            .named(msg::control_party_menu()),
        ))
}

/// The menu of the party: a join code, the reports, its settings, its
/// address, and the way out. The first three are there only for whom the
/// permissions allow them; an owner cannot leave, so their menu ends
/// before that.
pub(super) fn party_menu(tokens: &Tokens, model: &ShellModel, party: &PartyHeader) -> Stack {
    let mut rows = Column::new()
        .width(FILL)
        .padding(MENU_PADDING)
        .menu_arrows();
    let mut height = MENU_PADDING * 2.0;
    if party.access.create_codes {
        rows = rows.child(menu_row(
            tokens,
            model,
            (
                "party-menu-code",
                Icon::Ticket,
                msg::party_menu_create_join_code(),
            ),
            Command::CreatePartyJoinCode,
            false,
        ));
        height += MENU_ROW;
    }
    if party.access.opens(PartySettingsPage::Reports) {
        let row = menu_row(
            tokens,
            model,
            (
                "party-menu-reports",
                Icon::Report,
                msg::party_menu_reports(),
            ),
            Command::ShowPartySettings(PartySettingsPage::Reports),
            false,
        );
        let count = open_count(
            tokens,
            TextRole::CaptionStrong,
            "party-menu-reports-count",
            &party.access,
        );
        rows = rows.child(match count {
            Some(count) => row.child(count),
            None => row,
        });
        height += MENU_ROW;
    }
    if let Some(page) = party.access.pages.first() {
        rows = rows.child(menu_row(
            tokens,
            model,
            (
                "party-menu-settings",
                Icon::Settings,
                msg::party_menu_settings(),
            ),
            Command::ShowPartySettings(*page),
            false,
        ));
        height += MENU_ROW;
    }
    rows = rows.child(menu_row(
        tokens,
        model,
        (
            "party-menu-address",
            Icon::Copy,
            msg::party_menu_copy_address(),
        ),
        Command::Admin(AdminCommand::CopyPartyAddress),
        false,
    ));
    height += MENU_ROW;
    if !party.owned {
        rows = rows
            .child(
                Row::new()
                    .width(FILL)
                    .height(MENU_RULE)
                    .padding_custom(Padding::new().top(4.0).right(4.0).left(4.0))
                    .child(Rect::new(FILL, 1.0).background(tokens.hairline)),
            )
            .child(menu_row(
                tokens,
                model,
                ("party-menu-leave", Icon::Leave, msg::party_menu_leave()),
                Command::AskLeaveParty,
                true,
            ));
        height += MENU_RULE + MENU_ROW;
    }
    // A popup is measured without a height limit, so the glass needs its
    // height spelled out.
    glass(&tokens.menu, rows)
        .id("party-menu-list")
        .width(MENU_WIDTH)
        .height(height)
}
