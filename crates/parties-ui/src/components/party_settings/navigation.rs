//! The navigation of the settings of a party, in the left panel: the party, the
//! way back to its channels, and the pages the user may open.

use lurq::{
    components::{Button, Column, Rect, Row, Spacer},
    layout::{Alignment, layout_kind::Justify},
    node::{Element, padding::Padding},
};

use super::super::{
    avatar::party_picture,
    control::{Grouped, Said, control},
    icon::{Icon, icon},
    open_reports::open_count,
    surface::{FILL, surfaced},
};
use crate::{
    commands::Command,
    model::{Access, PartyHeader, PartySettingsPage},
    msg,
    theme::{Animated, TextRole, Tokens, tokens::RADIUS_CONTROL, typography::text},
    view_model::ShellModel,
};

/// Height of a row of the navigation.
const NAV_ROW: f32 = 36.0;

const fn page_icon(page: PartySettingsPage) -> Icon {
    match page {
        PartySettingsPage::Overview => Icon::Overview,
        PartySettingsPage::Channels => Icon::Hash,
        PartySettingsPage::Roles => Icon::PartyShield,
        PartySettingsPage::Members => Icon::Members,
        PartySettingsPage::Plugins => Icon::Plug,
        PartySettingsPage::JoinCodes => Icon::Ticket,
        PartySettingsPage::Reports => Icon::Report,
        PartySettingsPage::Bans => Icon::Ban,
        PartySettingsPage::AuditLog => Icon::AuditLog,
    }
}

/// The party, the way back to its channels, and the pages.
pub(super) fn navigation(
    tokens: &Tokens,
    model: &ShellModel,
    party: &PartyHeader,
    current: PartySettingsPage,
) -> Column {
    let hover = tokens.row_hover.fill;
    let list = Column::new()
        .width(FILL)
        .flex(1.0)
        .spacing(2.0)
        .child(
            Row::new()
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
                        Some(picture) => {
                            party_picture(picture, 36.0, tokens.tile_party.radius).into()
                        }
                        None => Element::from(icon(Icon::of_party(party.icon), 18.0, tokens.text)),
                    }),
                )
                .child(
                    Column::new()
                        .flex(1.0)
                        .spacing(1.0)
                        .child(text(TextRole::Title, tokens.text, &party.name))
                        .child(text(
                            TextRole::Caption,
                            tokens.text_muted,
                            msg::party_menu_settings(),
                        )),
                ),
        )
        .child(
            control(tokens)
                .id("party-settings-back")
                .width(FILL)
                .height(NAV_ROW)
                .padding_horizontal(10.0)
                .spacing(10.0)
                .align_items(Alignment::Center)
                .rounded(RADIUS_CONTROL)
                .hover_fill(hover)
                .on_click(model.command(Command::ClosePartySettings))
                .child(icon(Icon::Back, 16.0, tokens.text_secondary))
                .child(text(
                    TextRole::Label,
                    tokens.text,
                    msg::party_settings_back(),
                )),
        )
        .child(
            Column::new()
                .width(FILL)
                .padding_custom(Padding::new().top(6.0).bottom(7.0))
                .child(Rect::new(FILL, 1.0).background(tokens.hairline)),
        );
    // Only the pages the permissions open.
    let mut pages = Column::new().width(FILL).spacing(2.0).arrows();
    for page in party.access.pages.iter().copied() {
        pages = pages.child(nav_row(tokens, model, &party.access, page, page == current));
    }
    list.child(pages)
}

fn nav_row(
    tokens: &Tokens,
    model: &ShellModel,
    access: &Access,
    page: PartySettingsPage,
    current: bool,
) -> Button {
    let (icon_color, label_color) = if current {
        (tokens.accent, tokens.text)
    } else {
        (tokens.text_secondary, tokens.text_secondary)
    };
    let row = control(tokens)
        .shows_page(current)
        .id(format!("party-settings-{}", page.slug()))
        .width(FILL)
        .height(NAV_ROW)
        .padding_horizontal(10.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .on_click(model.command(Command::ShowPartySettings(page)))
        .child(icon(page_icon(page), 16.0, icon_color))
        .child(text(TextRole::Label, label_color, page.label()));
    let count = (page == PartySettingsPage::Reports)
        .then(|| {
            open_count(
                tokens,
                TextRole::CaptionStrong,
                "party-settings-reports-count",
                access,
            )
        })
        .flatten();
    let row = match count {
        Some(count) => row.child(Spacer::new().flex(1.0)).child(count),
        None => row,
    };
    let row = row.selectable(current, tokens.row_selected, tokens.row_hover.fill);
    if current { row.class("current") } else { row }
}
