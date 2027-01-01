//! The party has something else by the time the file is to go than what the
//! question said: nothing is sent, and the right question comes.

use std::sync::Arc;

use parties_core::AddPluginError;

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::adding::{ADDED, path, sketch};
use super::adding_fails::not_added;
use super::*;
use crate::model::{AddNumber, Press};

/// The party answers the sending of `number` with what it has by now: the
/// plugin, which somebody else added. Gives the number of the next question.
fn is_outdated(page: &mut Page, number: AddNumber) -> AddNumber {
    page.answers(number, not_added(AddPluginError::PartyChanged));
    assert_eq!(page.view.prompt, None);
    assert!(page.toasts().is_empty());
    assert_eq!(page.shown().adds, Press::Waits);
    let (again, call) = page.step();
    assert_eq!(call, AddingCall::Read(path()));
    assert_ne!(again, number);
    page.answers(again, AddingDone::Read(Ok(Arc::new(sketch(true)))));
    let offered = page.offered();
    assert_eq!((offered.number, offered.is_update), (again, true));
    assert!(offered.about.contains("1.0.0"), "{}", offered.about);
    again
}

/// Approved as what it is by now, an update: it is not turned on.
fn ends_as_an_update(page: &mut Page, number: AddNumber) {
    page.press(PluginCommand::ApproveFile(number));
    let file = Arc::new(sketch(true));
    let turns_on = false;
    assert_eq!(page.step(), (number, AddingCall::Send { file, turns_on }));
    page.answers(number, ADDED);
    assert!(!page.holds());
}

/// Two add the same plugin at once. The other one was quicker and turned it
/// off again, and "Try again" is pressed after that.
#[test]
fn again_asks_anew_when_the_party_has_the_plugin_by_then() {
    let mut page = Page::with(&two());
    let first = page.sends(sketch(false));
    page.answers(first, not_added(AddPluginError::AnotherOnItsWay));
    let failed = page.not_added().number;
    page.press(PluginCommand::AddAgain(failed));
    let (number, call) = page.step();
    assert!(matches!(call, AddingCall::Send { turns_on: true, .. }));
    let next = is_outdated(&mut page, number);
    // A second press on the button of the question before approves nothing.
    page.press(PluginCommand::ApproveFile(first));
    page.press(PluginCommand::ApproveFile(number));
    assert!(page.holds() && page.view.prompt.is_some());
    ends_as_an_update(&mut page, next);
}

#[test]
fn the_first_answer_is_asked_for_anew_as_well() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    let next = is_outdated(&mut page, number);
    ends_as_an_update(&mut page, next);
}

/// Nothing is asked where nobody sees it, and nothing is forgotten.
#[test]
fn the_new_question_waits_for_its_page() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.go(Command::ClosePartySettings);
    page.answers(number, not_added(AddPluginError::PartyChanged));
    let (next, _) = page.step();
    page.answers(next, AddingDone::Read(Ok(Arc::new(sketch(true)))));
    assert_eq!(page.view.prompt, None);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    assert_eq!(page.offered().number, next);
}
