//! The role editor: which role it is about, what is changed on it, and its
//! save.

use parties_proto::v2;

use super::super::{ask, front};
use super::{name_of, role_removal};
use crate::live::effect::{Effect, PartyRequest, SettingsSave, Then};
use crate::live::project::{role_color, role_draft, role_list, wire_color};
use crate::live::source::{PartyData, SessionSource, Sources, by_rank};
use crate::live::view::{RoleDraft, ViewState, stays_or_next};
use crate::model::{PartySettingsPage, Role, RoleId, RoleKind, Roles, UserId, role_name_kept};
use crate::msg;

#[cfg(test)]
mod tests;

/// The role in the editor as the user has edited it, for what is done to it
/// there. `None` while the party does not have it: it went in this very turn,
/// or the roles are not here yet. Once the next role is on show, a press from
/// the picture before is taken for that one. It is no more than a change that
/// is not saved, or a dialog that names the role it asks about. What is sent
/// at once names its role itself ([`move_role`], [`remove_holder`]).
pub(in crate::live::route) fn edited_role(view: &ViewState, data: &PartyData) -> Option<Role> {
    let edited = view.admin.role_draft.as_ref();
    let is_there = edited.is_none_or(|draft| data.roles.contains(draft.id.0));
    is_there.then(|| role_draft(&role_list(data), view))
}

/// Puts a role into the editor as the party has it; the name field shows its
/// name from now on.
pub(super) fn edit_role(view: &mut ViewState, role: Option<RoleId>) {
    view.admin.role_draft = role.map(RoleDraft::new);
    view.admin.role_name_typed = None;
}

/// What was typed into the name field is a change of the role it was typed
/// for, from the first letter on.
pub(super) fn take_typed(view: &mut ViewState, data: &PartyData) {
    if view.admin.role_name_typed.is_some() {
        change_role(view, data, |_| ());
    }
}

/// Changes the role in the editor.
pub(super) fn change_role(
    view: &mut ViewState,
    data: &PartyData,
    change: impl FnOnce(&mut RoleDraft),
) {
    let edited = edited_role(view, data);
    let typed = view.admin.role_name_typed.take();
    let Some(role) = edited else {
        return;
    };
    // A new role does not take the place of the one the user goes on with.
    view.admin.awaited_role.forget();
    let mut draft = draft_of(view, role.id);
    if let Some(typed) = typed.filter(|_| role.kind == RoleKind::Custom) {
        draft.name.set(typed);
    }
    change(&mut draft);
    view.admin.role_draft = Some(draft);
}

/// Changes how the role in the editor looks: `everyone` looks like nothing.
pub(super) fn change_looks(
    view: &mut ViewState,
    data: &PartyData,
    change: impl FnOnce(&mut RoleDraft),
) {
    let is_custom = edited_role(view, data).is_some_and(|role| role.kind == RoleKind::Custom);
    change_role(view, data, |draft| {
        if is_custom {
            change(draft);
        }
    });
}

/// What the user changed on this role so far.
fn draft_of(view: &ViewState, id: RoleId) -> RoleDraft {
    let draft = view.admin.role_draft.clone();
    let draft = draft.filter(|draft| draft.id == id);
    draft.unwrap_or_else(|| RoleDraft::new(id))
}

/// Moves a role one place up or down among the roles the party made: the
/// party is given the whole order, lowest first. One that is gone moves no
/// other.
pub(super) fn move_role(
    (party, session): (u64, &SessionSource),
    role: RoleId,
    up: bool,
) -> Vec<Effect> {
    let data = &session.data;
    let mut list = role_list(data);
    let Some((at, to)) = Roles::move_target(&list, role, up) else {
        return Vec::new();
    };
    list.swap(at, to);
    let name = list[to].name.clone();
    vec![ask(
        party,
        session,
        PartyRequest::ReorderRoles(v2::ReorderRoles {
            role_ids: list
                .iter()
                .rev()
                .filter(|role| role.kind == RoleKind::Custom)
                .map(|role| role.id.0)
                .collect(),
        }),
        msg::failed_move_role(&name),
        Then::Nothing,
    )]
}

/// Takes a role from a member. Nothing when the party does not have the role
/// any more, or the member does not hold it: no other role is taken instead.
pub(super) fn remove_holder(
    view: &ViewState,
    (party, session): (u64, &SessionSource),
    role: RoleId,
    user: UserId,
) -> Vec<Effect> {
    let data = &session.data;
    let mut list = role_list(data).into_iter();
    let held = list.find(|it| {
        it.id == role
            && it.kind == RoleKind::Custom
            && it.holders.iter().any(|holder| holder.user == user)
    });
    let Some(role) = held else {
        return Vec::new();
    };
    vec![ask(
        party,
        session,
        PartyRequest::RevokeRole(v2::RevokeRole {
            user_id: user.0,
            role_id: role.id.0,
        }),
        msg::failed_take_role(&role.name, &name_of(view, data, party, user.0)),
        Then::Nothing,
    )]
}

/// Saves the role editor: the role as the party has it by now, with every
/// change of the user. A name that the party would refuse is sent as it was
/// typed: the answer says what is wrong with it. While a save of a role is
/// under way there is no second one, of this role or another.
pub(super) fn save_role(
    view: &mut ViewState,
    data: &PartyData,
    party: u64,
    session: &SessionSource,
) -> Vec<Effect> {
    if view.admin.saves.of_a_role(party) {
        return Vec::new();
    }
    let Some(role) = edited_role(view, data) else {
        return Vec::new();
    };
    let Some(now) = data.roles.get(role.id.0) else {
        return Vec::new();
    };
    let mut draft = draft_of(view, role.id);
    // What the party has already is no change.
    draft.settle(now, role_color(now.color));
    let name = draft.name.wanted(role_name_kept);
    // The field shows the name as the party will keep it.
    draft.name.send(name.clone(), &now.name);
    let nothing = v2::UpdateRole {
        role_id: now.id,
        base_revision: now.revision,
        ..v2::UpdateRole::default()
    };
    let permissions = role.permissions.bits();
    let update = v2::UpdateRole {
        name,
        color: draft.color.map(wire_color),
        permissions: (permissions != now.permissions).then_some(permissions),
        hoisted: draft.hoisted,
        mentionable: draft.mentionable,
        ..nothing.clone()
    };
    // The draft stays as edited until the party says that the role is so.
    view.admin.role_draft = Some(draft);
    if update == nothing {
        return Vec::new();
    }
    let save = SettingsSave::Role(role.id);
    view.admin.saves.begin(party, save);
    vec![ask(
        party,
        session,
        PartyRequest::UpdateRole(update),
        msg::failed_save_role(&now.name),
        Then::Saved(save),
    )]
}

/// The role on show stays while the party has it, wherever the others move,
/// and what is typed, switched or asked is about it. What was changed is let
/// go of once the party has it. While a save is under way that is only the name
/// that was sent: a change that is what the party still has is another once the
/// save is over.
pub(in crate::live::route) fn upkeep(view: &mut ViewState, sources: &Sources) {
    let Some((party, session)) = front(view, sources) else {
        return;
    };
    let data = &session.data;
    // Every party has `everyone`: the roles of this one are not here yet.
    if data.roles.is_empty() {
        return;
    }
    follow_role(view, data);
    role_removal::close_when_gone(view, data);
    take_typed(view, data);
    let is_saving = view.admin.saves.of_a_role(party);
    if let Some(draft) = &mut view.admin.role_draft
        && let Some(now) = data.roles.get(draft.id.0)
    {
        if is_saving {
            draft.name.look(&now.name, role_name_kept);
        } else {
            draft.settle(now, role_color(now.color));
        }
    }
}

/// Keeps a role in the editor while its page is open. When that role is gone,
/// the next one takes its place, and everything that was changed goes with
/// the one it was changed on. One that the user just made is on show once the
/// party tells of it.
fn follow_role(view: &mut ViewState, data: &PartyData) {
    let before = core::mem::replace(&mut view.admin.roles_before, data.roles.clone());
    let is_open = view.party_settings == Some(PartySettingsPage::Roles);
    let is_there = |role: &RoleId| data.roles.contains(role.0);
    if let Some(made) = view.admin.awaited_role.arrived(is_open, is_there) {
        edit_role(view, Some(made));
    }
    let edited = view.admin.role_draft.as_ref().map(|draft| draft.id);
    if let Some(gone) = edited.filter(|role| !is_there(role)) {
        let before = ids_of(&by_rank(&before, data.everyone_role_id));
        edit_role(view, stays_or_next(&before, &gone, is_there));
    }
    if is_open && view.admin.role_draft.is_none() {
        let first = ids_of(&data.roles_by_rank()).first().copied();
        view.admin.role_draft = first.map(RoleDraft::new);
    }
}

fn ids_of(roles: &[&v2::Role]) -> Vec<RoleId> {
    roles.iter().map(|role| RoleId(role.id)).collect()
}
