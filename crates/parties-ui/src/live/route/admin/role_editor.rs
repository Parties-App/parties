//! The role editor: what is changed on a role, and its save.

use parties_proto::v2;

use super::super::{ask, front};
use crate::live::effect::{Effect, PartyRequest, SettingsSave, Then};
use crate::live::project::{role_color, role_draft, role_list, wire_color};
use crate::live::source::{PartyData, SessionSource, Sources};
use crate::live::view::{RoleDraft, ViewState};
use crate::model::{RoleId, RoleKind};
use crate::msg;

#[cfg(test)]
mod tests;

/// Changes the role in the editor.
pub(super) fn change_role(
    view: &mut ViewState,
    data: &PartyData,
    change: impl FnOnce(&mut RoleDraft),
) {
    let id = role_draft(&role_list(data), view).id;
    let mut draft = draft_of(view, id);
    if let Some(typed) = view.admin.role_name_typed.take() {
        draft.name = Some(typed);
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
    let is_custom = role_draft(&role_list(data), view).kind == RoleKind::Custom;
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

/// Saves the role editor: the role as the party has it by now, with the name
/// field and every change of the user. While a save of a role is under way
/// there is no second one, of this role or another.
pub(super) fn save_role(
    view: &mut ViewState,
    data: &PartyData,
    party: u64,
    session: &SessionSource,
) -> Vec<Effect> {
    if view.admin.saves.of_a_role(party) {
        return Vec::new();
    }
    let role = role_draft(&role_list(data), view);
    let Some(now) = data.roles.get(role.id.0) else {
        return Vec::new();
    };
    let name = role.name.trim();
    let mut draft = draft_of(view, role.id);
    draft.name = (role.kind == RoleKind::Custom && !name.is_empty()).then(|| name.to_owned());
    // What the party has already is no change.
    draft.settle(now, role_color(now.color));
    let nothing = v2::UpdateRole {
        role_id: now.id,
        base_revision: now.revision,
        ..v2::UpdateRole::default()
    };
    let permissions = role.permissions.bits();
    let update = v2::UpdateRole {
        name: draft.name.clone(),
        color: draft.color.map(wire_color),
        permissions: (permissions != now.permissions).then_some(permissions),
        hoisted: draft.hoisted,
        mentionable: draft.mentionable,
        ..nothing.clone()
    };
    // The draft stays as edited until the party says that the role is so.
    view.admin.role_draft = Some(draft);
    view.admin.role_name_typed = None;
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

/// Lets go of what was changed once the party has it. Not while a save is
/// under way: a change that is what the party still has is another once the
/// save is over.
pub(in crate::live::route) fn upkeep(view: &mut ViewState, sources: &Sources) {
    let Some((party, session)) = front(view, sources) else {
        return;
    };
    let admin = &mut view.admin;
    if admin.saves.of_a_role(party) {
        return;
    }
    let roles = &session.data.roles;
    let edited = admin.role_draft.as_mut();
    if let Some((draft, now)) =
        edited.and_then(|draft| roles.get(draft.id.0).map(|now| (draft, now)))
    {
        if let Some(typed) = admin.role_name_typed.take() {
            draft.name = Some(typed);
        }
        draft.settle(now, role_color(now.color));
    } else if admin.role_name_typed.is_some() {
        let shown = session.data.roles_by_rank();
        let name = shown.first().map(|role| role.name.as_str());
        admin
            .role_name_typed
            .take_if(|typed| Some(typed.as_str()) == name);
    }
}
