//! What is said when a plugin could not be added from a file, in the words of
//! the table of the design, and what the buttons under it do.

use std::io::ErrorKind;
use std::sync::Arc;
use std::time::Duration;

use parties_core::{AddPluginError, ConnectionState, PluginFileError, TransferError};
use parties_proto::limits::MAX_PLUGINS;
use parties_proto::v2::PluginPackageFault;

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::adding::{SKETCH, path, sketch};
use super::*;
use crate::model::{AddNext, PluginStep, Press};

const FILE: &str = "sketch.pplug";
const AGAIN: AddNext = AddNext::Again(Press::Acts);

fn unread(error: PluginFileError) -> Page {
    let mut page = Page::with(&two());
    let number = page.chooses();
    page.answers(number, AddingDone::Read(Err(error)));
    page
}

fn unsent(error: AddPluginError, is_update: bool) -> Page {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(is_update));
    page.answers(number, AddingDone::Arrived);
    page.answers(number, not_added(error));
    page
}

pub(super) fn not_added(error: AddPluginError) -> AddingDone {
    AddingDone::Added {
        result: Err(error),
        turned_on: None,
    }
}

/// The title, the text and the button a page shows.
fn says(page: &Page) -> (String, String, AddNext) {
    let said = page.not_added();
    (said.title, said.text, said.next)
}

/// Each fault of a package says the same, whoever found it.
#[test]
fn a_package_that_is_refused_says_what_is_wrong_with_it() {
    use PluginPackageFault as Fault;
    let rows = [
        (
            Fault::NoPackage,
            "sketch.pplug is not a plugin. The file of a plugin ends in .pplug.",
        ),
        (
            Fault::Damaged,
            "sketch.pplug is damaged. Get it once more from whoever made it.",
        ),
        (
            Fault::Unspecified,
            "sketch.pplug is damaged. Get it once more from whoever made it.",
        ),
        (
            Fault::TooLarge,
            "sketch.pplug is too large. A plugin has 64.0 MB at most.",
        ),
        (
            Fault::Newer,
            "sketch.pplug was made for a newer server. Update the server first, then add it.",
        ),
        (
            Fault::Older,
            "sketch.pplug was made for an older server. Ask whoever made it for a newer version.",
        ),
    ];
    for (fault, text) in rows {
        let here = unread(PluginFileError::Refused {
            fault,
            reason: "said to whoever made it".to_owned(),
        });
        let there = unsent(AddPluginError::Refused { fault }, false);
        for page in [here, there] {
            let (title, said, next) = says(&page);
            assert_eq!(title, "This file cannot be added", "{fault:?}");
            assert_eq!(said, text, "{fault:?}");
            assert_eq!(next, AddNext::AnotherFile, "{fault:?}");
        }
    }
}

#[test]
fn a_file_that_was_not_read_says_why() {
    let page = unread(PluginFileError::Io(ErrorKind::PermissionDenied));
    let title = msg::plugins_file_refused().to_owned();
    let text = "sketch.pplug could not be read on this computer.".to_owned();
    assert_eq!(says(&page), (title.clone(), text, AddNext::AnotherFile));

    let page = unread(PluginFileError::List(RequestError::TimedOut));
    let text = "The party did not answer in time.".to_owned();
    assert_eq!(says(&page), (title, text, AGAIN));
}

/// Every end of the sending has its words and its buttons.
#[test]
fn a_plugin_that_was_not_added_says_why() {
    let full = msg::plugins_add_full(MAX_PLUGINS);
    let removing = "The files of the Sketch that was removed are still being deleted. \
                    Try again in a moment. If that does not help, restart the server.";
    let quicker = "The party has another file of Sketch now than the one you saw. \
                   Look at it in the list.";
    let unapproved = "The file arrived, the approval did not. Look at it in the list. \
                      The party did not answer in time.";
    let rows = [
        (
            AddPluginError::FileChanged,
            "Sketch was not added",
            "The file is not the one you saw any more. Choose it once more.",
            AddNext::AnotherFile,
        ),
        (
            AddPluginError::AnotherOnItsWay,
            "Sketch was not added",
            "Somebody else is adding a plugin right now. Try again in a moment.",
            AGAIN,
        ),
        (
            AddPluginError::StillRemoving,
            "Sketch was not added",
            removing,
            AGAIN,
        ),
        (
            AddPluginError::Full,
            "Sketch was not added",
            &full,
            AddNext::Nothing,
        ),
        (
            AddPluginError::Disconnected,
            "Sketch may not have arrived",
            "The connection was lost on the way. Look at the list when you are back.",
            AGAIN,
        ),
        (
            AddPluginError::NotWhatWasShown,
            "Sketch was not approved",
            quicker,
            AddNext::Nothing,
        ),
        (
            AddPluginError::NotApproved(RequestError::TimedOut),
            "Sketch was not approved",
            unapproved,
            AddNext::Nothing,
        ),
        (
            AddPluginError::Failed(TransferError::TimedOut),
            "Sketch was not added",
            "Nothing moved for too long.",
            AGAIN,
        ),
    ];
    for (error, title, text, next) in rows {
        let mut page = unsent(error.clone(), false);
        assert_eq!(says(&page), (title.to_owned(), text.to_owned(), next));
        // Nothing is on its way, and the list is asked for again.
        assert_eq!(page.on_its_way(), None);
        page.lists(&two());
        // Of an update the title says so.
        let (of_update, ..) = says(&unsent(error, true));
        let instead = title.replace("added", "updated");
        assert_eq!(of_update, instead);
        // "Close" ends it.
        page.go(Command::CancelPrompt);
        assert_eq!(page.view.prompt, None);
        assert!(!page.holds());
        assert_eq!(page.shown().adds, Press::Acts);
    }
}

/// "Try again" sends the file that was approved, and asks nothing.
#[test]
fn again_sends_the_same_file() {
    for is_update in [false, true] {
        let mut page = unsent(AddPluginError::AnotherOnItsWay, is_update);
        page.lists(&two());
        let failed = page.not_added().number;
        page.press(PluginCommand::AddAgain(failed));
        let (number, call) = page.step();
        assert_ne!(number, failed);
        let file = Arc::new(sketch(is_update));
        let turns_on = !is_update;
        assert_eq!(call, AddingCall::Send { file, turns_on });
        assert_eq!(page.view.prompt, None);
        let step = page.on_its_way().expect("it is on its way").step;
        assert_eq!(step, PluginStep::Sending(0));
        // The answer to the first try is not one to the second.
        page.answers(failed, not_added(AddPluginError::Full));
        assert!(page.on_its_way().is_some());
        // What is not asked for again is not tried again either.
        page.press(PluginCommand::ChooseAnotherFile(number));
        page.press(PluginCommand::AddAgain(number));
        assert!(page.asked.is_empty());
    }
}

/// Nothing was approved yet: it is read again, and the question comes.
#[test]
fn again_reads_the_file_when_the_list_did_not_come() {
    let mut page = unread(PluginFileError::List(RequestError::TimedOut));
    page.lists(&two());
    page.now += 5_000;
    page.press(PluginCommand::AddAgain(page.not_added().number));
    let (number, call) = page.step();
    assert_eq!(call, AddingCall::Read(path()));
    assert_eq!(page.view.prompt, None);
    // The while after which it is said begins anew.
    assert_eq!(page.on_its_way(), None);
    page.settle(Outcome::Tick);
    assert_eq!(page.on_its_way(), None);
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    assert_eq!(page.offered().number, number);
}

#[test]
fn another_file_is_chosen_in_the_dialog_of_the_system() {
    let mut page = unread(PluginFileError::Io(ErrorKind::NotFound));
    page.lists(&two());
    let failed = page.not_added().number;
    // It is not read once more.
    page.press(PluginCommand::AddAgain(failed));
    assert!(page.asked.is_empty());
    page.press(PluginCommand::ChooseAnotherFile(failed));
    let (number, call) = page.step();
    assert_eq!(call, AddingCall::Choose);
    assert_eq!(page.view.prompt, None);
    page.answers(number, AddingDone::Chosen(None));
    assert!(!page.holds());
}

/// There is nothing to try while the party is not there. The button comes back
/// with it, and the dialog stays.
#[test]
fn after_a_lost_connection_it_is_tried_again_once_the_party_is_back() {
    let mut page = unsent(AddPluginError::Disconnected, false);
    page.asked.clear();
    let number = page.not_added().number;
    data(&mut page.sources).connection = ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
    };
    page.turn();
    assert_eq!(page.not_added().next, AddNext::Again(Press::Rests));
    page.press(PluginCommand::AddAgain(number));
    assert!(page.holds());
    assert_eq!(page.not_added().number, number);
    data(&mut page.sources).connection = ConnectionState::Connected;
    page.turn();
    page.asked.clear();
    assert_eq!(page.not_added().next, AGAIN);
    page.press(PluginCommand::AddAgain(number));
    assert!(matches!(page.step().1, AddingCall::Send { .. }));
}

/// With the page closed there is no dialog: a notice says all of it, once.
#[test]
fn what_nobody_sees_is_said_in_a_notice() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.go(Command::ClosePartySettings);
    page.answers(number, not_added(AddPluginError::AnotherOnItsWay));
    page.wait(0);
    let text = "Could not add Sketch. Somebody else is adding a plugin right now. \
                Try again in a moment.";
    assert_eq!(page.toasts(), [text]);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.wait(0);
    assert_eq!(page.view.prompt, None);
    assert_eq!(page.toasts(), [text]);

    let mut page = Page::with(&two());
    let number = page.chooses();
    page.go(Command::ClosePartySettings);
    let fault = PluginPackageFault::Damaged;
    let reason = String::new();
    let refused = PluginFileError::Refused { fault, reason };
    page.answers(number, AddingDone::Read(Err(refused)));
    page.wait(0);
    let text = format!(
        "{} {}",
        msg::failed_add_plugin(FILE),
        msg::plugins_file_damaged(FILE)
    );
    assert_eq!(page.toasts(), [text]);
}

/// A dialog that was read is over with its page, and no notice repeats it.
#[test]
fn what_was_seen_is_not_said_again() {
    let mut page = unsent(AddPluginError::Full, false);
    page.turn();
    page.go(Command::ClosePartySettings);
    page.wait(0);
    assert!(page.toasts().is_empty());
    assert!(!page.holds());
    let all = [listed(SKETCH, "Sketch")];
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&all);
    assert_eq!(page.view.prompt, None);
}
