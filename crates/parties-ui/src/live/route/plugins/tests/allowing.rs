//! "Allow everybody", in a party that is older than activities.

use parties_perm::Permissions;

use super::super::super::super::effect::{Answer, Ask, PartyRequest};
use super::super::super::super::source::PartyData;
use super::super::super::super::testing::{EVERYONE, role, table};
use super::*;
use crate::commands::AdminCommand;
use crate::model::PluginsOffer;

#[test]
fn everybody_gets_the_permission_and_keeps_the_others() {
    let mut page = Page::with(&two());
    assert_eq!(page.shown().nobody_may, PluginsOffer::Offered);
    let before = everyone(data(&mut page.sources));
    let effects = page.press(PluginCommand::AllowEverybody);
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request was expected, not {effects:?}");
    };
    let Ask {
        request: PartyRequest::UpdateRole(update),
        ..
    } = &**ask
    else {
        panic!("not a role: {:?}", ask.request);
    };
    let more = before | Permissions::USE_ACTIVITIES;
    assert_eq!(update.role_id, EVERYONE);
    assert_eq!(update.permissions, Some(more.bits()));
    assert_eq!(page.shown().nobody_may, PluginsOffer::UnderWay);
    assert_eq!(page.press(PluginCommand::AllowEverybody), []);

    // The role comes with an event, and the offer goes.
    allow(data(&mut page.sources), more);
    assert_eq!(page.shown().nobody_may, PluginsOffer::None);
}

fn everyone(party: &PartyData) -> Permissions {
    let role = party.roles.get(EVERYONE).expect("the role of everybody");
    Permissions::from_bits_truncate(role.permissions)
}

fn allow(party: &mut PartyData, permissions: Permissions) {
    let everyone = role(EVERYONE, "everyone", 0, permissions);
    party.roles = table(vec![everyone], |role| role.id);
}

/// Somebody sets it by hand, in the editor of roles.
#[test]
fn the_offer_goes_when_a_role_is_given_the_permission_in_the_editor() {
    let mut page = Page::with(&two());
    assert_eq!(page.shown().nobody_may, PluginsOffer::Offered);
    let select = AdminCommand::SelectRole(RoleId(EVERYONE));
    page.go(Command::Admin(select));
    let may = AdminCommand::SetRolePermission(Permissions::USE_ACTIVITIES, true);
    page.go(Command::Admin(may));
    let effects = page.go(Command::Admin(AdminCommand::SaveRole));
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request was expected, not {effects:?}");
    };
    let PartyRequest::UpdateRole(update) = &ask.request else {
        panic!("not a role: {:?}", ask.request);
    };
    let permissions = Permissions::from_bits_truncate(update.permissions.expect("permissions"));
    assert!(permissions.contains(Permissions::USE_ACTIVITIES));
    // Not before the party has it.
    assert_ne!(page.shown().nobody_may, PluginsOffer::None);
    allow(data(&mut page.sources), permissions);
    page.turn();
    assert_eq!(page.shown().nobody_may, PluginsOffer::None);
}

/// The notice is about the roles, and what it says is true all the same.
#[test]
fn a_room_that_allows_it_leaves_the_offer() {
    let mut page = Page::with(&two());
    let party = data(&mut page.sources);
    let mut rooms: Vec<_> = (party.channels.values())
        .map(|row| v2::Channel::clone(row))
        .collect();
    for room in &mut rooms {
        room.overwrites = vec![v2::Overwrite {
            target: Some(v2::overwrite::Target::RoleId(EVERYONE)),
            allow: Permissions::USE_ACTIVITIES.bits(),
            deny: 0,
        }];
    }
    assert!(!rooms.is_empty());
    party.channels = table(rooms, |room| room.id);
    page.turn();
    assert_eq!(page.shown().nobody_may, PluginsOffer::Offered);
    assert_eq!(
        msg::plugins_nobody_may_text(),
        "Unless a channel allows it, only administrators can use them."
    );
}

/// The role was looked at on "Roles" before, and is changed there afterwards:
/// the save there is not one of the role as it was looked at.
#[test]
fn a_later_save_of_the_role_leaves_the_permission_there() {
    let mut page = Page::with(&two());
    let select = AdminCommand::SelectRole(RoleId(EVERYONE));
    page.go(Command::Admin(select));
    let before = everyone(data(&mut page.sources));
    let first = page.press(PluginCommand::AllowEverybody);
    let more = before | Permissions::USE_ACTIVITIES;
    allow(data(&mut page.sources), more);
    page.turn();
    let [Effect::Request(ask)] = first.as_slice() else {
        panic!("one request was expected, not {first:?}");
    };
    page.settle(Outcome::Request {
        party: 1,
        failed: ask.failed.clone(),
        then: ask.then.clone(),
        result: Ok(Answer::Saved(1)),
    });

    let ban = AdminCommand::SetRolePermission(Permissions::BAN_MEMBERS, true);
    page.go(Command::Admin(ban));
    let effects = page.go(Command::Admin(AdminCommand::SaveRole));
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request was expected, not {effects:?}");
    };
    let PartyRequest::UpdateRole(update) = &ask.request else {
        panic!("not a role: {:?}", ask.request);
    };
    let sent = more | Permissions::BAN_MEMBERS;
    assert_eq!(update.permissions, Some(sent.bits()));
}

#[test]
fn a_manager_who_cannot_change_roles_only_hears_of_it() {
    let mut page = Page::open(with_plugins(false));
    // Not before the list is there: the page has something to say then.
    assert_eq!(page.shown().nobody_may, PluginsOffer::None);
    page.lists(&two());
    assert_eq!(page.shown().nobody_may, PluginsOffer::Said);
    assert_eq!(page.press(PluginCommand::AllowEverybody), []);
}
