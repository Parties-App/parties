//! A role that the user just made, until the party tells everybody of it.

use super::on_show::{ADMIN, HELPER, opened};
use super::*;

/// The page with Admin and Helper, and Moderator was just made.
fn waiting() -> Editor {
    let mut editor = opened();
    editor.ranks(&[ADMIN, HELPER]);
    let effects = editor.does(AdminCommand::NewRole);
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request: {effects:?}");
    };
    let row = role(MODERATOR.0, "New role", 1, Permissions::EMPTY);
    editor.answers((**ask).clone(), Ok(Answer::Role(row)));
    editor
}

#[test]
fn a_new_role_is_on_show_once_it_is_there() {
    let mut editor = waiting();
    assert_eq!(editor.shown().id, ADMIN);
    editor.types("Admins");
    editor.ranks(&[ADMIN, MODERATOR, HELPER]);
    let shown = editor.shown();
    assert_eq!((shown.id, shown.name.as_str()), (MODERATOR, "Moderator"));
    assert!(!editor.unsaved());
}

/// It never comes, for somebody took it away at once.
#[test]
fn the_role_on_show_is_changed_while_another_is_waited_for() {
    let mut editor = waiting();
    editor.types("Admins");
    assert!(editor.unsaved());
    let (_, update) = editor.save().expect("a name");
    assert_eq!(update.role_id, ADMIN.0);
    editor.ranks(&[HELPER]);
    assert_eq!(editor.shown().id, HELPER);
}

#[test]
fn a_press_on_a_row_ends_the_waiting() {
    for pressed in [ADMIN, HELPER] {
        let mut editor = waiting();
        editor.does(AdminCommand::SelectRole(pressed));
        editor.ranks(&[ADMIN, MODERATOR, HELPER]);
        assert_eq!(editor.shown().id, pressed);
    }
}

/// The answer comes after the press.
#[test]
fn a_press_on_a_row_ends_the_waiting_for_the_answer_too() {
    let mut editor = opened();
    editor.ranks(&[ADMIN, HELPER]);
    let effects = editor.does(AdminCommand::NewRole);
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request: {effects:?}");
    };
    editor.does(AdminCommand::SelectRole(HELPER));
    editor.ranks(&[ADMIN, MODERATOR, HELPER]);
    let row = role(MODERATOR.0, "New role", 1, Permissions::EMPTY);
    editor.answers((**ask).clone(), Ok(Answer::Role(row)));
    assert_eq!(editor.shown().id, HELPER);
}

#[test]
fn leaving_the_page_ends_the_waiting() {
    for away in [None, Some(PartySettingsPage::Overview)] {
        let mut editor = waiting();
        editor.view.party_settings = away;
        editor.turn();
        editor.ranks(&[ADMIN, MODERATOR, HELPER]);
        editor.view.party_settings = Some(PartySettingsPage::Roles);
        editor.turn();
        assert_eq!(editor.shown().id, ADMIN);
    }
}
