//! Which role is in the editor while the roles move, go and come, and which
//! role the question before a deletion is about.

use super::*;
use crate::model::{ConfirmAction, Prompt};

pub(super) const ADMIN: RoleId = RoleId(102);
pub(super) const HELPER: RoleId = RoleId(103);

/// The page as it opens, with nobody having chosen a role: the first of
/// Admin, Moderator and Helper is on show.
pub(super) fn opened() -> Editor {
    let mut editor = Editor::open();
    editor.view.party_settings = None;
    editor.ranks(&[ADMIN, MODERATOR, HELPER]);
    editor.view.admin.role_draft = None;
    editor.view.party_settings = Some(PartySettingsPage::Roles);
    editor.turn();
    assert_eq!(editor.shown().id, ADMIN);
    editor
}

fn name_of(role: RoleId) -> &'static str {
    match role {
        ADMIN => "Admin",
        MODERATOR => "Moderator",
        _ => "Helper",
    }
}

impl Editor {
    /// The party has these roles by now, highest first, and the window does
    /// not know yet: the turn of it has begun, and goes on with the next.
    pub(super) fn has(&mut self, roles: &[RoleId]) {
        self.toolkit.take_in(&mut self.view, &self.sources);
        let ranked = roles.iter().rev().zip(1..);
        let rows = ranked
            .map(|(id, position)| role(id.0, name_of(*id), position, Permissions::KICK_MEMBERS));
        let everyone = role(EVERYONE, "everyone", 0, Permissions::VIEW_CHANNEL);
        let rows = core::iter::once(everyone).chain(rows).collect();
        data(&mut self.sources).roles = table(rows, |role| role.id);
    }

    pub(super) fn ranks(&mut self, roles: &[RoleId]) {
        self.has(roles);
        self.turn();
    }

    /// "Move down", as the party is asked for it: the roles, highest first.
    fn moves_down(&mut self) -> Vec<RoleId> {
        let role = self.shown().id;
        let effects = self.does(AdminCommand::MoveRole { role, up: false });
        let [Effect::Request(ask)] = effects.as_slice() else {
            panic!("one request: {effects:?}");
        };
        let PartyRequest::ReorderRoles(order) = &ask.request else {
            panic!("not an order: {:?}", ask.request);
        };
        order.role_ids.iter().rev().map(|id| RoleId(*id)).collect()
    }

    /// "Delete" in the dialog: which roles the party is asked to delete.
    fn accepts(&mut self) -> Vec<RoleId> {
        let effects =
            self.turn_of(|view, sources| route(view, sources, Command::AcceptPrompt, NOW));
        let deleted = effects.iter().map(|effect| match effect {
            Effect::Request(ask) => match &ask.request {
                PartyRequest::DeleteRole(delete) => RoleId(delete.role_id),
                other => panic!("not a deletion: {other:?}"),
            },
            other => panic!("not a request: {other:?}"),
        });
        deleted.collect()
    }
}

fn conflict() -> RequestError {
    RequestError::Conflict {
        message: "another revision".to_owned(),
    }
}

/// The role the open dialog asks about.
fn asked(editor: &Editor) -> Option<RoleId> {
    match &editor.view.prompt {
        Some(Prompt::Confirm(confirm)) => match confirm.action {
            ConfirmAction::DeleteRole(role) => Some(role),
            other => panic!("not a role: {other:?}"),
        },
        _ => None,
    }
}

#[test]
fn a_typed_name_stays_with_its_role_when_that_moves() {
    let mut editor = opened();
    editor.types("Admins");
    let order = editor.moves_down();
    assert_eq!(order, [MODERATOR, ADMIN, HELPER]);
    editor.ranks(&order);
    let shown = editor.shown();
    assert_eq!((shown.id, shown.name.as_str()), (ADMIN, "Admins"));
    let (_, update) = editor.save().expect("a name");
    assert_eq!(
        (update.role_id, update.name.as_deref()),
        (ADMIN.0, Some("Admins"))
    );
}

#[test]
fn a_role_that_is_moved_twice_goes_two_places() {
    let mut editor = opened();
    for expected in [[MODERATOR, ADMIN, HELPER], [MODERATOR, HELPER, ADMIN]] {
        let order = editor.moves_down();
        assert_eq!(order, expected);
        editor.ranks(&order);
    }
}

#[test]
fn a_role_that_is_read_stays_when_somebody_moves_another_above_it() {
    let mut editor = opened();
    editor.ranks(&[MODERATOR, ADMIN, HELPER]);
    assert_eq!(editor.shown().id, ADMIN);
    editor.allow(Permissions::BAN_MEMBERS, true);
    let (_, update) = editor.save().expect("a change");
    assert_eq!(update.role_id, ADMIN.0);
}

#[test]
fn what_is_typed_during_a_save_goes_with_its_role() {
    let mut editor = opened();
    editor.does(AdminCommand::SelectRole(MODERATOR));
    editor.allow(Permissions::BAN_MEMBERS, true);
    let (ask, _) = editor.save().expect("a change");
    editor.types("Watch");
    editor.turn();
    let draft = editor.view.admin.role_draft.as_ref().expect("a draft");
    assert_eq!(draft.name.text(), Some("Watch"), "not only in the field");
    assert_eq!(editor.view.admin.role_name_typed, None);
    editor.allow(Permissions::MUTE_MEMBERS, true);
    editor.ranks(&[ADMIN, HELPER]);
    // The one after it is on show, as the party has it.
    let helper = editor.sources.sessions[0].data.roles.get(HELPER.0);
    let permissions = helper.expect("a role").permissions;
    let as_it_is = |editor: &Editor| {
        let shown = editor.shown();
        assert_eq!((shown.id, shown.name.as_str()), (HELPER, "Helper"));
        assert_eq!(shown.permissions.bits(), permissions);
        assert!(!editor.unsaved());
    };
    as_it_is(&editor);
    editor.answers(ask, Err(conflict()));
    as_it_is(&editor);
    assert!(editor.save().is_none());
    // Nothing is below the last but `everyone`.
    editor.ranks(&[ADMIN]);
    assert_eq!(editor.shown().id, RoleId(EVERYONE));
}

/// The last letter and the news that the role went come in one turn.
#[test]
fn a_letter_for_a_role_that_went_is_not_one_for_the_next() {
    let mut editor = opened();
    editor.types("Admins");
    editor.ranks(&[MODERATOR, HELPER]);
    let shown = editor.shown();
    assert_eq!((shown.id, shown.name.as_str()), (MODERATOR, "Moderator"));
    assert!(!editor.unsaved());
}

/// The role went, and the press was on its way: it is meant for no other.
#[test]
fn what_was_pressed_for_a_role_that_went_changes_no_other() {
    let pressed = [
        AdminCommand::SetRolePermission(Permissions::BAN_MEMBERS, true),
        AdminCommand::SetRoleHoisted(true),
        AdminCommand::MoveRole {
            role: ADMIN,
            up: false,
        },
        AdminCommand::DeleteRole,
        AdminCommand::AddRoleHolder,
        AdminCommand::ResetRole,
        AdminCommand::SaveRole,
    ];
    for command in pressed {
        let mut editor = opened();
        editor.types("Admins");
        editor.has(&[MODERATOR, HELPER]);
        let press = Command::Admin(command.clone());
        let asked = route(&mut editor.view, &editor.sources, press, NOW);
        editor.turn();
        assert_eq!(asked, [], "{command:?}");
        assert_eq!(editor.view.prompt, None, "{command:?}");
        let shown = editor.shown();
        assert_eq!((shown.id, shown.name.as_str()), (MODERATOR, "Moderator"));
        assert!(!editor.unsaved(), "{command:?}");
    }
}

/// A session that just began has no roles yet: none of them is gone.
#[test]
fn what_was_changed_stays_while_the_roles_are_not_here() {
    let mut editor = Editor::open();
    editor.allow(Permissions::BAN_MEMBERS, true);
    let roles = data(&mut editor.sources).roles.clone();
    data(&mut editor.sources).roles = table(Vec::new(), |role: &v2::Role| role.id);
    editor.turn();
    data(&mut editor.sources).roles = roles;
    editor.turn();
    assert_eq!(editor.shown().id, MODERATOR);
    assert!(editor.unsaved());
}

/// The next role is on show by now, and the press was drawn for the one
/// that went.
#[test]
fn a_move_of_a_role_that_went_moves_no_other() {
    let mut editor = opened();
    editor.ranks(&[MODERATOR, HELPER]);
    assert_eq!(editor.shown().id, MODERATOR);
    let role = ADMIN;
    assert_eq!(editor.does(AdminCommand::MoveRole { role, up: false }), []);
}

#[test]
fn the_question_closes_when_its_role_is_gone() {
    let mut editor = opened();
    editor.does(AdminCommand::SelectRole(MODERATOR));
    editor.does(AdminCommand::DeleteRole);
    assert_eq!(asked(&editor), Some(MODERATOR));
    // Pressed before the window knew.
    let question = editor.view.prompt.clone();
    editor.has(&[ADMIN, HELPER]);
    assert_eq!(editor.accepts(), []);
    editor.view.prompt = question;
    editor.turn();
    assert_eq!(asked(&editor), None);
}

#[test]
fn the_role_that_was_asked_about_is_deleted_whichever_is_first_by_then() {
    let mut editor = opened();
    editor.does(AdminCommand::DeleteRole);
    assert_eq!(asked(&editor), Some(ADMIN));
    editor.ranks(&[MODERATOR, ADMIN, HELPER]);
    // Also when another role is in the editor by then.
    editor.view.admin.role_draft = Some(RoleDraft::new(HELPER));
    assert_eq!(asked(&editor), Some(ADMIN));
    assert_eq!(editor.accepts(), [ADMIN]);
}
