//! The permission "Use activities" where permissions are set: in the editor of
//! roles and in the overrides of voice rooms and of text channels. Headless,
//! driven with the pointer.

mod common;

use common::Harness;
use parties_perm::Permissions;
use parties_ui::{
    fixtures::ROLE_MODERATOR,
    model::{OverrideState, PartySettingsPage},
};

/// The second of "General": under "View channels", over "Manage channels".
#[track_caller]
fn is_second(shell: &mut Harness, [view, use_activities, manage]: [&str; 3]) {
    let mut top = |id: &str| shell.bounds(id).1;
    let tops = [top(view), top(use_activities), top(manage)];
    assert!(tops.is_sorted(), "{use_activities}: {tops:?}");
}

#[test]
fn the_use_of_activities_is_taken_from_a_role_and_given_back() {
    let mut shell = Harness::party_settings(PartySettingsPage::Roles);
    shell.click("roles-reset");
    let rows = ["viewchannel", "useactivities", "managechannels"];
    let rows = rows.map(|slug| format!("role-perm-{slug}"));
    is_second(&mut shell, rows.each_ref().map(String::as_str));
    // The role has it, as `everyone` of a new party does.
    for (on, summary) in [
        (false, "Use activities turned off for Moderator"),
        (true, "Use activities turned on for Moderator"),
    ] {
        shell.click("role-perm-useactivities");
        assert_eq!(shell.text("roles-unsaved-summary"), summary);
        shell.click("roles-save");
        let roles = shell.model.snapshot().party_admin.roles;
        let moderator = roles.get(ROLE_MODERATOR).expect("a role");
        let may = moderator.permissions.contains(Permissions::USE_ACTIVITIES);
        assert_eq!(may, on);
    }
}

#[test]
fn rooms_and_channels_allow_or_deny_the_use_of_activities() {
    for channel in ["admin-room-1", "admin-channel-2"] {
        let mut shell = Harness::party_settings(PartySettingsPage::Channels);
        shell.click(channel);
        let rows = ["viewchannel", "useactivities", "managechannels"];
        let rows = rows.map(|slug| format!("override-{slug}-deny"));
        is_second(&mut shell, rows.each_ref().map(String::as_str));
        shell.click("override-useactivities-deny");
        let state = shell.model.snapshot();
        let current = state.party_admin.channels.current().expect("everyone");
        assert_eq!(
            current.state(Permissions::USE_ACTIVITIES),
            OverrideState::Deny
        );
    }
}
