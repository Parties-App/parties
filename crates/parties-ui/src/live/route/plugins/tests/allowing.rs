//! "Allow everybody", in a party that is older than activities.

use parties_perm::Permissions;

use super::super::super::super::effect::{Ask, PartyRequest};
use super::super::super::super::source::PartyData;
use super::super::super::super::testing::{EVERYONE, role, table};
use super::*;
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

#[test]
fn a_manager_who_cannot_change_roles_only_hears_of_it() {
    let mut page = Page::open(with_plugins(false));
    // Not before the list is there: the page has something to say then.
    assert_eq!(page.shown().nobody_may, PluginsOffer::None);
    page.lists(&two());
    assert_eq!(page.shown().nobody_may, PluginsOffer::Said);
    assert_eq!(page.press(PluginCommand::AllowEverybody), []);
}
