//! The pages of the party settings, as the frames of the design draw them.

use super::{
    Pictures, glass_shell,
    party_admin::{self, ROLE_MEMBER},
};
use crate::model::{PartySettingsPage, ShellState, UserId};

/// The settings of the party, as their frames of the Glass design draw
/// them: on `page`, with what each frame has open.
pub fn glass_party_settings(pictures: &Pictures, page: PartySettingsPage) -> ShellState {
    let mut state = glass_shell(pictures);
    state.party_settings = Some(page);
    let admin = &mut state.party_admin;
    match page {
        // The Roles frame: Ban members turned on for Moderator, not saved.
        PartySettingsPage::Roles => {
            admin.roles.draft.permissions |= parties_perm::Permissions::BAN_MEMBERS;
        }
        // The Members frame: the menu of Maks is open.
        PartySettingsPage::Members => admin.members.menu = Some(UserId(5)),
        // The Join codes frame: a code was just created.
        PartySettingsPage::JoinCodes => {
            admin.join_codes.created = Some(party_admin::new_join_code(
                7,
                ROLE_MEMBER,
                party_admin::FIXTURE_NEW_CODE,
            ));
        }
        PartySettingsPage::Overview
        | PartySettingsPage::Channels
        | PartySettingsPage::Plugins
        | PartySettingsPage::Reports
        | PartySettingsPage::Bans
        | PartySettingsPage::AuditLog => {}
    }
    state
}
