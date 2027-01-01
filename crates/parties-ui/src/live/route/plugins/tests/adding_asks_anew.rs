//! The party has something else by the time the file is to go than what the
//! question said: nothing is sent, and the right question comes.

use std::sync::Arc;

use parties_core::AddPluginError;

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::adding::{ADDED, SKETCH, path, sketch};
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

/// Nothing is asked where nobody sees it, and nothing is forgotten. The user
/// believes that it is being added: a notice says once that it is not.
#[test]
fn the_new_question_waits_for_its_page() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.go(Command::ClosePartySettings);
    page.answers(number, not_added(AddPluginError::PartyChanged));
    let (next, _) = page.step();
    page.answers(next, AddingDone::Read(Ok(Arc::new(sketch(true)))));
    assert_eq!(page.view.prompt, None);
    page.wait(0);
    let text = "Could not add Sketch. The party has something else of it now. \
                Look at it again in Plugins.";
    assert_eq!(page.toasts(), [text]);
    page.wait(1);
    assert_eq!(page.toasts(), [text]);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    assert_eq!(page.offered().number, next);
    page.wait(1);
    page.go(Command::ClosePartySettings);
    page.wait(1);
    assert_eq!(page.toasts(), [text]);
    assert!(!page.holds());
}

/// Who sees the question needs no notice of it, and neither does who has not
/// answered one yet.
#[test]
fn a_question_that_is_seen_or_is_the_first_has_no_notice() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    is_outdated(&mut page, number);
    // The time is looked at for another reason.
    page.settle(Outcome::Tick);
    page.wait(1);
    page.go(Command::ClosePartySettings);
    page.wait(1);
    assert!(page.toasts().is_empty());

    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    let number = page.chooses();
    page.go(Command::ClosePartySettings);
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    page.wait(1);
    assert!(page.holds() && page.toasts().is_empty());
}

/// The answer to an approval was lost, and the party has all of it: the driver
/// comes to the end as if it had been sent. The plugin was new to the user, so
/// it is turned on, chosen, and nobody is asked.
#[test]
fn what_arrived_before_the_answer_was_lost_ends_as_added() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(number, not_added(AddPluginError::Disconnected));
    let failed = page.not_added().number;
    page.press(PluginCommand::AddAgain(failed));
    let (number, call) = page.step();
    assert!(matches!(call, AddingCall::Send { turns_on: true, .. }));
    page.answers(number, AddingDone::Arrived);
    page.answers(number, ADDED);
    assert!(!page.holds() && page.toasts().is_empty());
    assert_eq!(page.view.prompt, None);
    let mut all = two().to_vec();
    all.push(listed(SKETCH, "Sketch"));
    // The first was asked for before the answer, and another comes after it.
    page.lists(&all);
    page.lists(&all);
    let chosen = page.shown().chosen.expect("one is on show");
    assert_eq!(chosen.id, SKETCH);
}
