//! The party gets another owner while a plugin is added: what was the owner's
//! to decide is over, and what is sent already goes on.

use std::io::ErrorKind;
use std::sync::Arc;

use parties_core::{AddPluginError, PluginFileError};

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::adding::{ADDED, path, sketch};
use super::adding_fails::not_added;
use super::*;
use crate::model::{AddNext, AddNumber};

/// The user still manages the party, and does not own it any more.
fn gives_away(page: &mut Page) {
    page.sources = with_plugins(false);
}

/// Everything that waits for the owner, and its number.
fn waiting_for_the_owner() -> Vec<(Page, AddNumber)> {
    let with = |begin: &dyn Fn(&mut Page) -> AddNumber| {
        let mut page = Page::with(&two());
        let number = begin(&mut page);
        page.asked.clear();
        (page, number)
    };
    vec![
        with(&|page| {
            page.press(PluginCommand::AddFromFile);
            page.step().0
        }),
        with(&Page::chooses),
        with(&|page| page.reads(sketch(false))),
        with(&|page| {
            let number = page.chooses();
            let error = PluginFileError::Io(ErrorKind::NotFound);
            page.answers(number, AddingDone::Read(Err(error)));
            number
        }),
        with(&|page| {
            let number = page.sends(sketch(false));
            page.answers(number, not_added(AddPluginError::AnotherOnItsWay));
            number
        }),
    ]
}

/// The page is one for somebody who manages by then, with no word of the file.
#[test]
fn what_waits_for_the_owner_ends_with_the_ownership() {
    for (at, (mut page, number)) in waiting_for_the_owner().into_iter().enumerate() {
        assert!(page.holds(), "{at}");
        gives_away(&mut page);
        page.turn();
        assert!(!page.holds(), "{at}");
        assert_eq!(page.view.prompt, None, "{at}");
        // The answers that are on their way find nothing.
        page.answers(number, AddingDone::Chosen(Some(path())));
        page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
        page.wait(0);
        assert!(!page.holds() && page.toasts().is_empty(), "{at}");
        assert_eq!(page.view.prompt, None, "{at}");
    }
}

/// The press comes in the very turn in which the ownership is known to be gone.
#[test]
fn no_press_goes_on_for_somebody_who_is_no_owner() {
    for (at, (mut page, number)) in waiting_for_the_owner().into_iter().enumerate() {
        for press in [
            PluginCommand::ApproveFile,
            PluginCommand::AddAgain,
            PluginCommand::ChooseAnotherFile,
        ] {
            let mut page = Page {
                view: page.view.clone(),
                sources: with_plugins(false),
                now: page.now,
                asked: Vec::new(),
            };
            page.press(press(number));
            let changes = page.asked.iter().filter(|ask| !is_list(ask));
            assert_eq!(changes.count(), 0, "{at}");
            assert!(!page.holds(), "{at}");
        }
        page.turn();
        assert!(page.holds(), "{at}");
    }
}

#[test]
fn what_is_sent_goes_on_until_the_party_answers() {
    for (result, next) in [
        (ADDED, None),
        // Nothing to decide: it is only read.
        (not_added(AddPluginError::Full), Some(AddNext::Nothing)),
    ] {
        let mut page = Page::with(&two());
        let number = page.sends(sketch(false));
        gives_away(&mut page);
        page.answers(number, AddingDone::Sent(40));
        assert!(page.on_its_way().is_some());
        page.answers(number, AddingDone::Arrived);
        assert!(page.on_its_way().is_some());
        page.answers(number, result);
        assert_eq!(page.on_its_way(), None);
        assert_eq!(page.view.prompt.is_some(), next.is_some());
        assert_eq!(next.map(|_| page.not_added().next), next);
    }
    // What the party refuses him is not offered to him again.
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    gives_away(&mut page);
    page.answers(number, not_added(AddPluginError::FileChanged));
    assert!(!page.holds() && page.view.prompt.is_none());
    assert!(!matches!(
        page.asked.first().map(|ask| &ask.call),
        Some(PluginCall::Adding(_, AddingCall::Choose))
    ));
}
