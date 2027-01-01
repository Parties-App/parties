//! The cross beside who holds a role: it takes that role and no other.

use super::*;

/// The cross beside `user` in the list of who holds `role`.
fn takes(role: u64, user: u64) -> AdminCommand {
    AdminCommand::RemoveRoleHolder {
        role: RoleId(role),
        user: UserId(user),
    }
}

#[test]
fn taking_a_role_from_a_holder_is_a_request() {
    let sources = with_roles();
    let mut view = on_party();
    admin(&mut view, &sources, AdminCommand::SelectRole(RoleId(101)));
    let effects = admin(&mut view, &sources, takes(101, JONAS));
    let ask = request(&effects);
    assert_eq!(
        ask.request,
        PartyRequest::RevokeRole(v2::RevokeRole {
            user_id: JONAS,
            role_id: 101
        })
    );
    assert_eq!(ask.failed, "Could not take the role Moderator from Jonas.");
    // Someone who does not hold it has nothing taken.
    assert_eq!(admin(&mut view, &sources, takes(101, ME)), []);
    // Everybody is everybody.
    assert_eq!(admin(&mut view, &sources, takes(EVERYONE, JONAS)), []);
}

/// The cross was drawn for Moderator, which goes: Jonas holds the next role on
/// show too, and keeps it.
#[test]
fn a_cross_of_a_role_that_went_takes_no_other() {
    for is_next_on_show in [false, true] {
        let mut sources = with_roles();
        let mut view = on_party();
        view.party_settings = Some(PartySettingsPage::Roles);
        let party = data(&mut sources);
        let mut jonas = member(JONAS, "Jonas");
        jonas.role_ids = vec![101, 102];
        party.members = table(vec![member(ME, "Mila"), jonas], |member| member.user_id);
        admin(&mut view, &sources, AdminCommand::SelectRole(RoleId(101)));
        pages_upkeep(&mut view, &sources);

        let party = data(&mut sources);
        let rows = party.roles.values().map(|row| v2::Role::clone(row));
        let rows = rows.filter(|row| row.id != 101).collect();
        party.roles = table(rows, |role| role.id);
        if is_next_on_show {
            pages_upkeep(&mut view, &sources);
            let shown = view.admin.role_draft.as_ref().map(|draft| draft.id);
            assert_eq!(shown, Some(RoleId(102)));
        }
        assert_eq!(admin(&mut view, &sources, takes(101, JONAS)), []);
        // The cross that is drawn then takes what it stands for.
        assert_eq!(admin(&mut view, &sources, takes(102, JONAS)).len(), 1);
    }
}
