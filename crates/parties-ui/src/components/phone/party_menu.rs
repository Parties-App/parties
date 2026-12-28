//! What can be done about a party as a whole: the menu of the one in front,
//! opened from the head of its page, and the sheet of one of the list, which
//! a finger that rests on its row opens.

use lurq::{
    components::{Button, Column, Stack},
    node::Element,
};

use super::{
    buttons::able,
    connection_lost::lost_in_front,
    frame::Frame,
    navigation::Navigation,
    sheet_parts::{about_party, chosen, group_row, grouped, leads_on, sheet},
};
use crate::{
    commands::{AdminCommand, Command},
    components::{
        icon::Icon,
        open_reports::{Dot, open_count, with_dot},
    },
    model::{PartyCard, PartyHeader},
    msg,
    theme::{TextRole, Tokens},
    view_model::ShellModel,
};

/// The rows of the menu: what the user may do, and this device can. A join
/// code that cannot be copied is of no use to anybody.
struct Rows {
    reports: bool,
    code: bool,
    address: bool,
    leave: bool,
}

impl Rows {
    fn of(model: &ShellModel, party: &PartyHeader) -> Self {
        let copies = model.copies_texts();
        Self {
            reports: party.access.reads_reports(),
            code: copies && party.access.create_codes,
            address: copies,
            // An owner cannot leave.
            leave: !party.owned,
        }
    }
}

/// Whether the menu of the party in front has anything in it.
pub(super) fn has_rows(model: &ShellModel) -> bool {
    let rows = Rows::of(model, &model.party());
    model.switcher().connected.is_some()
        && (rows.reports || rows.code || rows.address || rows.leave)
}

/// The dot on the button that opens the menu.
const DOT: Dot = Dot {
    left: 28.0,
    top: 7.0,
    side: 9.0,
};

/// `button`, which opens the menu, with a dot on it while reports are open.
pub(super) fn with_reports(tokens: &Tokens, party: &PartyHeader, button: Element) -> Stack {
    with_dot(tokens, party.access.open_reports, DOT, button)
}

/// The way to what members reported, and how much of it is open.
fn reports(tokens: &Tokens, navigation: &Navigation, party: &PartyHeader) -> Button {
    let sign = Some((Icon::Report, tokens.text_secondary));
    let row = group_row(tokens, sign, tokens.text, msg::party_menu_reports());
    let id = "phone-party-menu-reports-count";
    let row = match open_count(tokens, TextRole::Micro, id, &party.access) {
        Some(count) => row.child(count),
        None => row,
    };
    let row = leads_on(tokens, row, None).id("phone-party-menu-reports");
    let is_there = lost_in_front(navigation.model()).is_none();
    able(row, is_there, navigation.on_press(Navigation::open_reports))
}

pub(super) fn party_menu(
    tokens: &Tokens,
    frame: &Frame,
    navigation: &Navigation,
    party: &PartyHeader,
) -> Column {
    let model = navigation.model();
    let plain = |glyph| Some((glyph, tokens.text_secondary));
    let rows = Rows::of(model, party);
    let code = rows.code.then(|| {
        let row = group_row(
            tokens,
            plain(Icon::Ticket),
            tokens.text,
            msg::party_menu_create_join_code(),
        );
        let row = leads_on(tokens, row, None).id("phone-party-menu-code");
        let act = chosen(model, Command::CreatePartyJoinCode);
        able(row, lost_in_front(model).is_none(), act)
    });
    let address = rows.address.then(|| {
        group_row(
            tokens,
            plain(Icon::Copy),
            tokens.text,
            msg::party_menu_copy_address(),
        )
        .id("phone-party-menu-address")
        .on_click(chosen(
            model,
            Command::Admin(AdminCommand::CopyPartyAddress),
        ))
    });
    let danger = tokens.danger_label;
    let leave = rows.leave.then(|| {
        group_row(
            tokens,
            Some((Icon::Leave, danger)),
            danger,
            msg::party_menu_leave(),
        )
        .id("phone-party-menu-leave")
        .on_click(chosen(model, Command::AskLeaveParty))
    });
    let mut content = sheet(frame).id("phone-party-menu").child(about_party(
        tokens,
        party.icon,
        party.picture.as_ref(),
        &party.name,
    ));
    if rows.reports {
        content = content.child(grouped(tokens, [reports(tokens, navigation, party)]));
    }
    if rows.code || rows.address {
        content = content.child(grouped(tokens, code.into_iter().chain(address)));
    }
    if rows.leave {
        content = content.child(grouped(tokens, leave));
    }
    content
}

/// The sheet of `party` of the list.
pub(super) fn listed_party(
    tokens: &Tokens,
    frame: &Frame,
    model: &ShellModel,
    party: &PartyCard,
) -> Column {
    let mut content = sheet(frame).id("phone-listed-party").child(about_party(
        tokens,
        party.icon,
        party.picture.as_ref(),
        &party.name,
    ));
    if !party.link.is_connected() {
        let sign = Some((Icon::Retry, tokens.text_secondary));
        let retry = group_row(tokens, sign, tokens.text, msg::common_try_again())
            .id("phone-listed-party-retry")
            .on_click(chosen(model, Command::RetryParty(party.id)));
        content = content.child(grouped(tokens, [retry]));
    }
    let danger = tokens.danger_label;
    let forget = group_row(
        tokens,
        Some((Icon::Trash, danger)),
        danger,
        msg::home_forget(),
    )
    .id("phone-listed-party-forget")
    .on_click(chosen(model, Command::AskForgetParty(party.id)));
    content.child(grouped(tokens, [forget]))
}
