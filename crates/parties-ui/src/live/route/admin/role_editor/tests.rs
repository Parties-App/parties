//! The role editor while the party changes: a save sends what the user
//! changed, on the role as it is by then.

use parties_core::RequestError;
use parties_perm::Permissions;
use parties_proto::v2;

use super::super::super::{route, settle};
use super::*;
use crate::commands::{AdminCommand, Command};
use crate::live::effect::{Answer, Ask, Outcome};
use crate::live::testing::toolkit::Toolkit;
use crate::live::testing::{EVERYONE, NOW, data, one_party, role, table};
use crate::live::view::Owned;
use crate::model::{PartyId, PartySettingsPage, Role, RoleColor, View};

mod awaited;
mod on_show;

const MODERATOR: RoleId = RoleId(101);
/// A permission of a server that is newer than this version.
const OF_LATER: u64 = 1 << 62;

/// The editor with "Moderator" in it, whom nobody but others changes yet.
struct Editor {
    view: ViewState,
    sources: Sources,
    toolkit: Toolkit,
}

impl Editor {
    fn open() -> Self {
        let mut sources = one_party();
        let party = data(&mut sources);
        party.server_permissions = Permissions::ALL;
        let mut moderator = role(101, "Moderator", 1, Permissions::KICK_MEMBERS);
        moderator.permissions |= OF_LATER;
        let everyone = role(EVERYONE, "everyone", 0, Permissions::VIEW_CHANNEL);
        party.roles = table(vec![everyone, moderator], |role| role.id);
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        view.party_settings = Some(PartySettingsPage::Roles);
        let toolkit = Toolkit::default();
        let mut editor = Self {
            view,
            sources,
            toolkit,
        };
        editor.does(AdminCommand::SelectRole(MODERATOR));
        editor
    }

    fn does(&mut self, command: AdminCommand) -> Vec<Effect> {
        self.turn_of(|view, sources| route(view, sources, Command::Admin(command), NOW))
    }

    fn turn_of(
        &mut self,
        input: impl FnOnce(&mut ViewState, &mut Sources) -> Vec<Effect>,
    ) -> Vec<Effect> {
        (self.toolkit).turn(&mut self.view, &mut self.sources, input)
    }

    fn turn(&mut self) {
        self.turn_of(|_, _| Vec::new());
    }

    fn allow(&mut self, permission: Permissions, on: bool) {
        self.does(AdminCommand::SetRolePermission(permission, on));
    }

    /// Another text in the name field: the next turn takes it.
    fn types(&mut self, name: &str) {
        let held = |held: &mut Owned| held.role_name = name.to_owned();
        self.toolkit.types(&self.view, &self.sources, held);
    }

    /// The role as the party has it.
    fn now(&mut self) -> v2::Role {
        let role = data(&mut self.sources).roles.get(MODERATOR.0);
        v2::Role::clone(role.expect("the role"))
    }

    /// Somebody changes the role, and the party says so.
    fn changed(&mut self, change: impl FnOnce(&mut v2::Role)) {
        let mut now = self.now();
        change(&mut now);
        now.revision += 1;
        self.turn_of(|_, sources| {
            let party = data(sources);
            let everyone = v2::Role::clone(party.roles.get(EVERYONE).expect("everyone"));
            party.roles = table(vec![everyone, now], |role| role.id);
            Vec::new()
        });
    }

    fn shown(&self) -> Role {
        let state = self.toolkit.shown(&self.view, &self.sources);
        state.party_admin.roles.draft.clone()
    }

    fn unsaved(&self) -> bool {
        let state = self.toolkit.shown(&self.view, &self.sources);
        state.party_admin.roles.unsaved()
    }

    /// What a save sends; `None` when there is nothing to save.
    fn save(&mut self) -> Option<(Ask, v2::UpdateRole)> {
        let effects = self.does(AdminCommand::SaveRole);
        let [Effect::Request(ask)] = effects.as_slice() else {
            assert_eq!(effects, []);
            return None;
        };
        let PartyRequest::UpdateRole(update) = &ask.request else {
            panic!("not a role: {:?}", ask.request);
        };
        Some(((**ask).clone(), update.clone()))
    }

    fn answers(&mut self, ask: Ask, result: Result<Answer, RequestError>) {
        let outcome = Outcome::Request {
            party: 1,
            failed: ask.failed,
            then: ask.then,
            result,
        };
        self.turn_of(|view, sources| settle(view, sources, outcome, NOW));
    }
}

fn may(role: &Role, permission: Permissions) -> bool {
    role.permissions.contains(permission)
}

#[test]
fn a_save_takes_nothing_back_that_somebody_else_changed() {
    let mut editor = Editor::open();
    editor.allow(Permissions::BAN_MEMBERS, true);
    editor.changed(|role| {
        role.permissions |= Permissions::USE_ACTIVITIES.bits();
        role.permissions &= !Permissions::KICK_MEMBERS.bits();
        role.name = "Guardian".to_owned();
        role.color = wire_color(RoleColor::Teal);
        role.hoisted = true;
        role.mentionable = true;
    });
    // The editor shows it, with what the user changed.
    let shown = editor.shown();
    assert_eq!(
        (shown.name.as_str(), shown.color),
        ("Guardian", RoleColor::Teal)
    );
    assert!(shown.hoisted && shown.mentionable);
    let now = editor.now();
    let (_, update) = editor.save().expect("a change");
    let permissions = OF_LATER | (Permissions::BAN_MEMBERS | Permissions::USE_ACTIVITIES).bits();
    let only = v2::UpdateRole {
        role_id: MODERATOR.0,
        base_revision: now.revision,
        permissions: Some(permissions),
        ..v2::UpdateRole::default()
    };
    assert_eq!(update, only);
}

#[test]
fn what_both_changed_is_as_the_user_wants_it() {
    let mut editor = Editor::open();
    editor.allow(Permissions::KICK_MEMBERS, false);
    editor.does(AdminCommand::SetRoleColor(RoleColor::Pink));
    editor.does(AdminCommand::SetRoleHoisted(true));
    editor.types("Watch");
    editor.changed(|role| {
        role.name = "Guardian".to_owned();
        role.color = wire_color(RoleColor::Teal);
    });
    let (_, update) = editor.save().expect("a change");
    assert_eq!(update.name.as_deref(), Some("Watch"));
    assert_eq!(update.color, Some(wire_color(RoleColor::Pink)));
    assert_eq!((update.hoisted, update.mentionable), (Some(true), None));
    assert_eq!(update.permissions, Some(OF_LATER));
}

/// A role that is only looked at holds nothing back.
#[test]
fn a_role_that_was_not_edited_follows_the_party() {
    let mut editor = Editor::open();
    // Changed, and changed back.
    editor.allow(Permissions::BAN_MEMBERS, true);
    editor.allow(Permissions::BAN_MEMBERS, false);
    editor.types("Moderato");
    editor.types("Moderator");
    editor.changed(|role| {
        role.permissions |= Permissions::BAN_MEMBERS.bits();
        role.name = "Guardian".to_owned();
    });
    let shown = editor.shown();
    assert!(may(&shown, Permissions::BAN_MEMBERS));
    assert_eq!(shown.name, "Guardian");
    assert!(!editor.unsaved());
    assert!(editor.save().is_none());
}

#[test]
fn what_was_saved_is_no_change_of_the_user_any_more() {
    let mut editor = Editor::open();
    editor.allow(Permissions::BAN_MEMBERS, true);
    editor.types(" Watch ");
    let (ask, _) = editor.save().expect("a change");
    // Pressed while the save is on its way: it is undone after it.
    editor.allow(Permissions::BAN_MEMBERS, false);
    editor.changed(|role| {
        role.permissions |= Permissions::BAN_MEMBERS.bits();
        role.name = "Watch".to_owned();
    });
    assert!(!may(&editor.shown(), Permissions::BAN_MEMBERS));
    let revision = editor.now().revision;
    editor.answers(ask, Ok(Answer::Saved(revision)));
    assert!(editor.unsaved());
    let (_, update) = editor.save().expect("the change back");
    assert_eq!(
        update.permissions,
        Some(OF_LATER | Permissions::KICK_MEMBERS.bits())
    );
    assert_eq!(update.name, None);
    // The name is that of the party: somebody else gives it another one.
    editor.changed(|role| role.name = "Guardian".to_owned());
    assert_eq!(editor.shown().name, "Guardian");
}

#[test]
fn a_save_that_failed_keeps_what_was_changed() {
    let mut editor = Editor::open();
    editor.allow(Permissions::BAN_MEMBERS, true);
    editor.types("Watch");
    let (ask, first) = editor.save().expect("a change");
    let conflict = RequestError::Conflict {
        message: "another revision".to_owned(),
    };
    editor.answers(ask, Err(conflict));
    let (_, second) = editor.save().expect("the same once more");
    assert_eq!(second, first);
}

/// The server trims a name and keeps one form of a letter: what is no change
/// there is none here, and takes no name back that somebody gives the role.
#[test]
fn a_name_is_compared_as_the_party_keeps_it() {
    let mut editor = Editor::open();
    editor.types("Moderator ");
    // The next word may follow the space.
    assert_eq!(editor.shown().name, "Moderator ");
    assert!(!editor.unsaved());
    editor.changed(|role| role.name = "Guardian".to_owned());
    assert_eq!(editor.shown().name, "Guardian");
    editor.allow(Permissions::BAN_MEMBERS, true);
    let (_, update) = editor.save().expect("a change");
    assert_eq!(update.name, None);

    // An accent typed after its letter.
    let mut editor = Editor::open();
    editor.types(" Cafe\u{301} ");
    assert!(editor.unsaved());
    let (ask, update) = editor.save().expect("a change");
    assert_eq!(update.name.as_deref(), Some("Caf\u{e9}"));
    editor.changed(|role| role.name = "Caf\u{e9}".to_owned());
    let revision = editor.now().revision;
    editor.answers(ask, Ok(Answer::Saved(revision)));
    assert!(!editor.unsaved());
    editor.changed(|role| role.name = "Guardian".to_owned());
    assert_eq!(editor.shown().name, "Guardian");
    assert!(editor.save().is_none());
}

/// The name was not sent: while the save is under way, a space at its end is
/// no more of a change than before.
#[test]
fn a_space_typed_during_a_save_takes_no_name_back() {
    let mut editor = Editor::open();
    editor.allow(Permissions::BAN_MEMBERS, true);
    let (ask, _) = editor.save().expect("a change");
    editor.types("Moderator ");
    editor.changed(|role| {
        role.permissions |= Permissions::BAN_MEMBERS.bits();
        role.name = "Guardian".to_owned();
    });
    let revision = editor.now().revision;
    editor.answers(ask, Ok(Answer::Saved(revision)));
    assert_eq!(editor.shown().name, "Guardian");
    assert!(!editor.unsaved());
    assert!(editor.save().is_none());
}

/// The name was sent: what the party still has is another once it is there.
#[test]
fn a_name_that_is_typed_back_during_its_save_is_a_change() {
    let mut editor = Editor::open();
    editor.types("Watch");
    let (ask, _) = editor.save().expect("a change");
    editor.types("Moderator");
    editor.changed(|role| role.name = "Watch".to_owned());
    let revision = editor.now().revision;
    editor.answers(ask, Ok(Answer::Saved(revision)));
    assert_eq!(editor.shown().name, "Moderator");
    let (_, update) = editor.save().expect("the name back");
    assert_eq!(update.name.as_deref(), Some("Moderator"));
}

/// The party has the name that was sent, and then somebody gives the role
/// another: no late answer makes the old one a change again, and none that
/// never comes.
#[test]
fn a_name_the_party_took_is_over_before_the_answer() {
    for result in [Ok(Answer::Saved(2)), Err(RequestError::TimedOut)] {
        let mut editor = Editor::open();
        editor.types("Watch");
        let (ask, _) = editor.save().expect("a change");
        editor.changed(|role| role.name = "Watch".to_owned());
        editor.changed(|role| role.name = "Guardian".to_owned());
        assert_eq!(editor.shown().name, "Guardian");
        editor.answers(ask, result);
        assert_eq!(editor.shown().name, "Guardian");
        assert!(editor.save().is_none());
    }
}

/// The same while the window did not see the name that was sent.
#[test]
fn a_save_that_ended_well_lets_go_of_the_name_it_sent() {
    let mut editor = Editor::open();
    editor.types("Watch");
    let (ask, _) = editor.save().expect("a change");
    editor.changed(|role| {
        role.name = "Guardian".to_owned();
        role.revision += 1;
    });
    assert_eq!(editor.shown().name, "Watch");
    editor.answers(ask, Ok(Answer::Saved(2)));
    assert_eq!(editor.shown().name, "Guardian");
    assert!(editor.save().is_none());
}

/// The party says what is wrong with it: nothing is put back or cut.
#[test]
fn a_name_that_is_refused_stays_as_it_was_typed() {
    for typed in ["", "two\nlines", &"a".repeat(65)] {
        let mut editor = Editor::open();
        editor.types(typed);
        assert!(editor.unsaved());
        let (ask, update) = editor.save().expect("a change");
        assert_eq!(update.name.as_deref(), Some(typed));
        let refused = RequestError::Invalid {
            message: "the name".to_owned(),
        };
        editor.answers(ask, Err(refused));
        assert_eq!(editor.shown().name, typed);
        assert!(editor.unsaved());
    }
}

#[test]
fn several_saves_in_a_row_each_send_what_is_new() {
    let mut editor = Editor::open();
    for on in [true, false, true, false] {
        editor.allow(Permissions::BAN_MEMBERS, on);
        let (ask, update) = editor.save().expect("a change");
        assert!(editor.save().is_none());
        let permissions = update.permissions.expect("permissions");
        assert_eq!(permissions & Permissions::BAN_MEMBERS.bits() != 0, on);
        // The answer comes before the party tells of it.
        let revision = editor.now().revision + 1;
        editor.answers(ask, Ok(Answer::Saved(revision)));
        assert!(editor.save().is_none());
        editor.changed(|role| role.permissions = permissions);
        assert!(!editor.unsaved());
    }
}
