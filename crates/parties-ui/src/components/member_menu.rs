//! The menu of a member on the Members page: what a moderator can do to
//! them, and the way to report them.

use lurq::{
    components::{Button, Column, Stack},
    layout::Alignment,
    node::padding::Padding,
};

use super::{
    control::{Grouped, Role, Said, control},
    icon::{Icon, icon},
    surface::{FILL, glass_fitted},
};
use crate::{
    commands::{AdminCommand, Command, ReportCommand},
    model::{Access, MemberRow, ReportSubject},
    msg,
    theme::{Animated, TextRole, Tokens, typography::text},
    view_model::ShellModel,
};

const MENU_WIDTH: f32 = 200.0;
const MENU_ROW: f32 = 34.0;
const MENU_PADDING: f32 = 6.0;
const MENU_RULE: f32 = 9.0;

/// Whether the menu of `row` has anything in it.
pub(super) fn has_menu(access: &Access, row: &MemberRow) -> bool {
    row.actions.any() || access.reports_member(row.is_self)
}

fn menu_row(tokens: &Tokens, id: String, glyph: Icon, label: &str, danger: bool) -> Button {
    let hover = tokens.menu_row_current.fill;
    let (icon_color, label_color) = if danger {
        (tokens.danger_icon, tokens.danger_label)
    } else {
        (tokens.text_secondary, tokens.text)
    };
    control(tokens)
        .role(Role::MenuItem)
        .id(id)
        .height(MENU_ROW)
        .padding_horizontal(10.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .rounded(tokens.menu_row_current.radius)
        .hover_fill(hover)
        .child(icon(glyph, 16.0, icon_color))
        .child(text(TextRole::Label, label_color, label))
}

/// What the user may do to `row`: what their permissions and their rank
/// allow, and report them. The user's own row offers only what one does to oneself.
pub(super) fn member_menu(
    tokens: &Tokens,
    model: &ShellModel,
    access: &Access,
    row: &MemberRow,
) -> Stack {
    let user = row.user;
    let actions = row.actions;
    let mut rows = Column::new()
        .menu_arrows()
        .min_width(MENU_WIDTH)
        .height(FILL)
        .padding(MENU_PADDING)
        .align_items(Alignment::Stretch);
    let mut height = MENU_PADDING * 2.0;
    if actions.roles {
        rows = rows.child(
            menu_row(
                tokens,
                "member-menu-roles".to_owned(),
                Icon::PartyShield,
                msg::member_menu_roles(),
                false,
            )
            .on_click(model.admin(AdminCommand::ChangeMemberRoles(user))),
        );
        height += MENU_ROW;
    }
    if actions.nickname {
        rows = rows.child(
            menu_row(
                tokens,
                "member-menu-nickname".to_owned(),
                Icon::Edit,
                msg::member_menu_nickname(),
                false,
            )
            .on_click(model.admin(AdminCommand::ChangeMemberNickname(user))),
        );
        height += MENU_ROW;
    }
    if actions.mute {
        let (label, mute) = if row.server_muted {
            (msg::member_menu_server_unmute(), false)
        } else {
            (msg::member_menu_server_mute(), true)
        };
        rows = rows.child(
            menu_row(
                tokens,
                "member-menu-mute".to_owned(),
                Icon::MicOff,
                label,
                false,
            )
            .on_click(model.admin(AdminCommand::SetServerMute(user, mute))),
        );
        height += MENU_ROW;
    }
    let reports = access.reports_member(row.is_self);
    if reports {
        let report = ReportCommand::Ask(ReportSubject::Member(user));
        rows = rows.child(
            menu_row(
                tokens,
                "member-menu-report".to_owned(),
                Icon::Report,
                msg::member_menu_report(),
                false,
            )
            .on_click(model.command(Command::Reports(report))),
        );
        height += MENU_ROW;
    }
    if actions.kick || actions.ban {
        // The rule parts what removes a member from the rest, when there
        // is a rest.
        if actions.roles || actions.nickname || actions.mute || reports {
            rows = rows.child(
                Column::new()
                    .height(MENU_RULE)
                    .padding_custom(Padding::new().top(4.0).right(4.0).left(4.0))
                    .align_items(Alignment::Stretch)
                    .child(Column::new().height(1.0).background(tokens.hairline)),
            );
            height += MENU_RULE;
        }
        if actions.kick {
            rows = rows.child(
                menu_row(
                    tokens,
                    "member-menu-kick".to_owned(),
                    Icon::Kick,
                    msg::member_menu_kick(),
                    false,
                )
                .on_click(model.admin(AdminCommand::KickMember(user))),
            );
            height += MENU_ROW;
        }
        if actions.ban {
            rows = rows.child(
                menu_row(
                    tokens,
                    "member-menu-ban".to_owned(),
                    Icon::Ban,
                    msg::member_menu_ban(),
                    true,
                )
                .on_click(model.admin(AdminCommand::BanMember(user))),
            );
            height += MENU_ROW;
        }
    }
    // A popup is measured without a height limit, so the glass needs its
    // height spelled out.
    glass_fitted(&tokens.menu, rows)
        .id("member-menu")
        .min_width(MENU_WIDTH)
        .height(height)
}
