//! "Delete role": the question, and the role it is about.

use parties_proto::v2;

use super::super::{ask, confirm};
use super::role_editor::edited_role;
use crate::live::effect::{Effect, PartyRequest, Then};
use crate::live::project::role_list;
use crate::live::source::{PartyData, SessionSource};
use crate::live::view::ViewState;
use crate::model::{Confirm, ConfirmAction, Prompt, Role, RoleId, RoleKind};
use crate::msg;

/// The lowest role the party made for itself, else `everyone`.
fn lowest_role(roles: &[Role]) -> Option<&Role> {
    roles
        .iter()
        .rev()
        .find(|role| role.kind == RoleKind::Custom)
        .or_else(|| roles.iter().find(|role| role.kind == RoleKind::Everyone))
}

/// Asks before the role in the editor is deleted.
pub(super) fn ask_delete_role(view: &mut ViewState, data: &PartyData) {
    let edited = edited_role(view, data).map(|role| role.id);
    let (this, others): (Vec<Role>, Vec<Role>) =
        (role_list(data).into_iter()).partition(|role| Some(role.id) == edited);
    let [role] = this.as_slice() else {
        return;
    };
    if role.kind != RoleKind::Custom {
        return;
    }
    let body = match (role.member_count, lowest_role(&others)) {
        (0, _) | (_, None) => msg::delete_role_nobody().to_owned(),
        (holders, Some(fallback)) => msg::delete_role_holders(holders, &fallback.name),
    };
    view.prompt = Some(confirm(
        ConfirmAction::DeleteRole(role.id),
        msg::delete_role_title(&role.name),
        &body,
        msg::common_delete(),
    ));
}

/// Deletes the role the question was about, if the party has it. It stays in
/// the editor until it is gone: the party may refuse.
pub(in crate::live::route) fn delete_role(
    view: &mut ViewState,
    role: RoleId,
    (party, session): (u64, &SessionSource),
) -> Vec<Effect> {
    let data = &session.data;
    let found = data.roles.get(role.0);
    let Some(row) = found.filter(|row| row.id != data.everyone_role_id) else {
        return Vec::new();
    };
    view.admin.role_filter.take_if(|filter| *filter == role);
    vec![ask(
        party,
        session,
        PartyRequest::DeleteRole(v2::DeleteRole { role_id: row.id }),
        msg::failed_delete_role(&row.name),
        Then::Nothing,
    )]
}

/// A question about a role that is gone closes.
pub(super) fn close_when_gone(view: &mut ViewState, data: &PartyData) {
    let is_of_none = |prompt: &Prompt| match prompt {
        Prompt::Confirm(Confirm {
            action: ConfirmAction::DeleteRole(role),
            ..
        }) => !data.roles.contains(role.0),
        _ => false,
    };
    view.prompt.take_if(|prompt| is_of_none(prompt));
}
