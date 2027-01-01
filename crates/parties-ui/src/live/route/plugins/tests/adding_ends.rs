//! How a plugin that is added from a file ends, and what becomes of it when
//! the page, the settings or the party leave the front meanwhile.

use std::sync::Arc;

use parties_core::{AddPluginError, PluginFileError, TransferError};
use parties_proto::v2::PluginState;

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::super::super::super::testing::record;
use super::adding::{ADDED, NIGHT, SKETCH, sketch};
use super::*;
use crate::model::{PluginStep, Press, Prompt};

const FILMS: SessionKey = SessionKey(2);

fn chosen(page: &Page) -> Option<String> {
    page.shown().chosen.map(|chosen| chosen.id)
}

fn three() -> Vec<ListedPlugin> {
    let mut all = two().to_vec();
    all.push(listed(SKETCH, "Sketch"));
    all
}

#[test]
fn a_plugin_that_was_added_is_chosen_once_it_is_listed() {
    for is_update in [false, true] {
        let mut page = Page::with(&two());
        let number = page.sends(sketch(is_update));
        page.answers(number, AddingDone::Arrived);
        page.answers(number, ADDED);
        assert_eq!(page.on_its_way(), None);
        assert_eq!(page.shown().adds, Press::Acts);
        assert_eq!(chosen(&page).as_deref(), Some(MUSIC));
        page.lists(&three());
        assert_eq!(chosen(&page).as_deref(), Some(SKETCH));
        assert!(page.toasts().is_empty());
        // Another list takes nobody back to it.
        page.press(PluginCommand::Select(MUSIC.to_owned()));
        page.press(PluginCommand::Load);
        page.lists(&three());
        assert_eq!(chosen(&page).as_deref(), Some(MUSIC));
    }
}

/// Who chose another plugin before the list came keeps it.
#[test]
fn a_plugin_that_was_added_does_not_take_the_place_of_a_later_choice() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(number, ADDED);
    page.press(PluginCommand::Select(POKER.to_owned()));
    page.lists(&three());
    assert_eq!(chosen(&page).as_deref(), Some(POKER));
}

#[test]
fn a_plugin_without_a_setting_says_so() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(number, ADDED);
    let mut all = three();
    all[2].info.state = PluginState::NeedsSettings as i32;
    page.lists(&all);
    let shown = page.shown();
    assert_eq!(shown.chosen.expect("it is on show").id, SKETCH);
    assert_eq!(shown.rows[2].stands, msg::plugins_is_incomplete());
}

/// Approved, and the party did not turn it on.
#[test]
fn a_plugin_that_was_not_turned_on_is_said_in_a_notice() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(
        number,
        AddingDone::Added {
            result: Ok(()),
            turned_on: Some(Err(RequestError::TimedOut)),
        },
    );
    let toasts = page.toasts();
    assert_eq!(toasts.len(), 1);
    assert!(toasts[0].starts_with(&msg::failed_turn_on_plugin("Sketch")));
    assert!(toasts[0].contains(msg::error_timed_out()));
    assert_eq!(page.view.prompt, None);
    page.lists(&three());
    assert_eq!(chosen(&page).as_deref(), Some(SKETCH));
}

#[test]
fn it_goes_on_while_another_page_or_none_is_open() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.go(Command::ShowPartySettings(PartySettingsPage::Members));
    page.answers(number, AddingDone::Sent(40));
    page.go(Command::ClosePartySettings);
    page.answers(number, AddingDone::Sent(60));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    let step = page.on_its_way().expect("it is on its way").step;
    assert_eq!(step, PluginStep::Sending(60));
    assert_eq!(page.shown().adds, Press::Waits);
    // It ends while nobody looks, and is chosen when somebody does.
    page.go(Command::ClosePartySettings);
    page.answers(number, ADDED);
    assert!(!page.holds());
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&three());
    page.lists(&three());
    assert_eq!(chosen(&page).as_deref(), Some(SKETCH));
}

/// Two parties: each has its own file, and a press reaches the one in front.
#[test]
fn each_party_has_its_own() {
    let mut sources = with_plugins(true);
    let mut films = with_plugins(true).sessions.remove(0);
    films.key = FILMS;
    films.party = Some(2);
    sources.sessions.push(films);
    sources.client.parties.push(record(2, "Film Club"));
    let mut page = Page::open(sources);
    page.lists(&two());
    let number = page.sends(sketch(false));

    page.go(Command::ShowView(View::Party(PartyId(2))));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    assert_eq!(page.on_its_way(), None);
    assert_eq!(page.shown().adds, Press::Acts);
    page.press(PluginCommand::StopAdding(number));
    assert!(page.holds());
    page.press(PluginCommand::AddFromFile);
    let ask = page.change();
    assert_eq!(ask.session, FILMS);
    assert!(matches!(
        ask.call,
        PluginCall::Adding(other, AddingCall::Choose) if other != number
    ));
    // What goes wrong in the first is no dialog of the second.
    let error = AddPluginError::Full;
    let (result, turned_on) = (Err(error), None);
    page.answers(number, AddingDone::Added { result, turned_on });
    assert_eq!(page.view.prompt, None);
    page.wait(0);
    assert_eq!(page.toasts().len(), 1);
    assert!(!page.holds());
}

/// The dialog comes back with its page when it was not seen, and is answered
/// with "Cancel" when it was.
#[test]
fn a_question_that_was_left_with_its_page_does_not_come_again() {
    let mut page = Page::with(&two());
    let number = page.chooses();
    page.go(Command::ShowPartySettings(PartySettingsPage::Members));
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    assert_eq!(page.view.prompt, None);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    assert_eq!(page.offered().number, number);
    page.go(Command::ClosePartySettings);
    assert!(!page.holds());
    assert_eq!(page.view.prompt, None);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    assert_eq!(page.view.prompt, None);
    assert_eq!(page.shown().adds, Press::Acts);
}

/// Another dialog of the page is open as the file is read: it is not taken
/// away, and the question comes after it.
#[test]
fn the_question_waits_for_another_dialog() {
    let mut page = Page::with(&two());
    let number = page.chooses();
    page.press(PluginCommand::AskRemove(MUSIC.to_owned()));
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    assert!(matches!(
        page.state().prompt,
        Some(Prompt::Plugin(PluginDialog::Remove(_)))
    ));
    page.go(Command::CancelPrompt);
    assert_eq!(page.offered().number, number);
}

#[test]
fn nothing_is_held_of_a_session_that_is_over() {
    for at in 0..3 {
        let mut page = Page::with(&two());
        let number = match at {
            0 => page.chooses(),
            1 => page.reads(sketch(false)),
            _ => page.sends(sketch(false)),
        };
        assert!(page.holds());
        page.sources.sessions.clear();
        page.turn();
        assert!(!page.holds(), "{at}");
        assert_eq!(page.view.prompt, None);
        page.answers(number, ADDED);
        assert!(!page.holds());
        page.wait(0);
        assert!(page.toasts().is_empty());
    }
}

/// The party was left before its list had the plugin that was added.
#[test]
fn nobody_waits_for_a_plugin_of_a_session_that_is_over() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(number, ADDED);
    let adding = &mut page.view.admin.plugins.adding;
    assert_eq!(adding.clone().take_added(NIGHT).as_deref(), Some(SKETCH));
    page.sources.sessions.clear();
    page.turn();
    assert_eq!(page.view.admin.plugins.adding.take_added(NIGHT), None);
}

/// A step that panicked says what its call comes to (`driver/adding.rs`), and
/// the button can be pressed again after each of them.
#[test]
fn after_a_step_that_broke_the_button_works_again() {
    let io = std::io::ErrorKind::Other;
    for (at, done) in [
        AddingDone::Chosen(None),
        AddingDone::Read(Err(PluginFileError::Io(io))),
        AddingDone::Added {
            result: Err(AddPluginError::Failed(TransferError::Io(io))),
            turned_on: None,
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut page = Page::with(&two());
        let number = match at {
            0 => {
                page.press(PluginCommand::AddFromFile);
                page.step().0
            }
            1 => page.chooses(),
            _ => page.sends(sketch(false)),
        };
        assert_eq!(page.shown().adds, Press::Waits);
        page.answers(number, done);
        page.go(Command::CancelPrompt);
        assert_eq!(page.shown().adds, Press::Acts, "{at}");
        page.press(PluginCommand::AddFromFile);
        assert!(matches!(page.step().1, AddingCall::Choose), "{at}");
    }
}

/// The queue of the driver was full: nobody waits for what was not asked.
#[test]
fn a_step_that_was_not_asked_for_ends_it() {
    let mut page = Page::with(&two());
    page.press(PluginCommand::AddFromFile);
    let ask = page.change();
    page.view.not_asked(&[Effect::Plugins(Box::new(ask))]);
    page.turn();
    assert!(!page.holds());
    assert_eq!(page.shown().adds, Press::Acts);
}

#[test]
fn a_notice_of_another_party_is_not_left_to_wait() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.go(Command::ClosePartySettings);
    let (result, turned_on) = (Err(AddPluginError::Full), None);
    page.answers(number, AddingDone::Added { result, turned_on });
    // The window is woken for it at once.
    assert!(page.view.next_expiry().is_some_and(|at| at <= page.now));
    page.settle(Outcome::Tick);
    assert!(!page.holds());
    assert_eq!(page.view.admin.plugins.adding.of(NIGHT), None);
    assert!(page.view.next_expiry().is_none_or(|at| at > page.now));
}
