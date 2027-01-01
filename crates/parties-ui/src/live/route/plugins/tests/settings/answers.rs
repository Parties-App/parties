//! What the party answers to a save, and what was typed meanwhile.

use super::*;

/// What is shown is what was saved, from the answer on and not from the next
/// list.
#[test]
fn a_save_that_was_taken_is_no_change_any_more() {
    let mut page = page();
    page.types("name", " red ");
    page.save();
    assert!(page.settings().unwrap().saving);
    let (save, _) = page.saved();
    page.save_ends(save, Ok(()));
    assert_eq!(page.field("name"), "red");
    assert_eq!(page.unsaved(), None);
    assert!(!page.settings().unwrap().saving);
    assert!(page.asked.iter().any(is_list), "the list is asked for anew");
    assert!(page.toasts().is_empty());
}

/// The party says what the plugin has for it in the next list.
#[test]
fn an_empty_field_goes_back_to_what_the_plugin_has() {
    let mut page = page();
    page.types("name", "");
    page.save();
    let (save, changes) = page.saved();
    assert_eq!(changes, [("name".to_owned(), None)]);
    page.save_ends(save, Ok(()));
    assert_eq!(page.unsaved(), None);
    page.now_has(with("name", |name| {
        name.value = "white".to_owned();
        name.is_set = false;
    }));
    assert_eq!(page.field("name"), "white");
}

#[test]
fn there_is_one_save_at_a_time() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    page.types("name", "green");
    assert!(page.save().is_empty());
    let (save, _) = page.saved();
    page.save_ends(save, Ok(()));
    // What was typed since is a change, and is sent by the next.
    assert_eq!(page.field("name"), "green");
    page.save();
    assert_eq!(page.saved().1, [change("name", "green")]);
}

/// A list that was made before the save came: the field does not go back.
#[test]
fn a_list_from_before_the_answer_takes_nothing_back() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    page.now_has(music());
    assert_eq!(page.field("name"), "red");
    assert!(page.unsaved().is_some());
}

/// The one typed over the one on its way is the old value again: it is a
/// change as soon as the save is through.
#[test]
fn what_is_put_back_while_a_save_is_on_its_way_is_a_change_after_it() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.types("name", "blue");
    page.save_ends(save, Ok(()));
    assert_eq!(page.field("name"), "blue");
    page.save();
    assert_eq!(page.saved().1, [change("name", "blue")]);
}

/// The list that has what was sent comes before the answer of the save: what
/// was put back is still on show, and a change by that list.
#[test]
fn what_is_put_back_outlasts_a_list_that_comes_before_the_answer() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.types("name", "blue");
    page.now_has(with("name", |setting| setting.value = "red".to_owned()));
    assert_eq!(page.field("name"), "blue");
    page.save_ends(save, Ok(()));
    page.save();
    assert_eq!(page.saved().1, [change("name", "blue")]);
}

#[test]
fn reset_during_a_save_shows_what_is_on_its_way() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.types("name", "green");
    page.types("chips", "70");
    page.press(PluginCommand::ResetSettings(MUSIC.to_owned()));
    assert_eq!(page.field("name"), "red");
    assert_eq!(page.field("chips"), "50");
    page.save_ends(save, Ok(()));
    assert_eq!(page.field("name"), "red");
    assert_eq!(page.unsaved(), None);
}

#[test]
fn a_refused_value_says_so_in_its_field_and_gets_the_keyboard() {
    let mut page = page();
    page.types("name", "red");
    page.types("chips", "70");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(refuses("chips", PluginSettingFault::OutOfRange)));
    let says = page.row("chips").fault_text();
    assert_eq!(says.as_deref(), Some("From 0 to 100."));
    assert!(page.row("name").fault_text().is_none());
    assert_eq!(page.settings().unwrap().focus.unwrap().key, "chips");
    assert!(matches!(page.unsaved(), Some(SettingsUnsaved::Problem(_))));
    assert!(page.toasts().is_empty());
    // It is not asked again with the same.
    page.save();
    assert!(page.asked.iter().all(is_list));
    page.types("chips", "60");
    page.save();
    let both = [change("name", "red"), change("chips", "60")];
    assert_eq!(page.saved().1, both);
}

/// A reason of a later version has words as well.
#[test]
fn a_reason_this_version_does_not_know_is_said_in_the_field() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(refuses("name", PluginSettingFault::Unspecified)));
    let says = page.row("name").fault_text();
    assert_eq!(
        says.as_deref(),
        Some("The party did not accept that value.")
    );
}

/// The value it is about is in no field any more.
#[test]
fn a_refusal_of_what_was_typed_over_is_a_toast() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.types("name", "green");
    page.save_ends(save, Err(refuses("name", PluginSettingFault::NotALine)));
    assert!(page.row("name").fault_text().is_none());
    assert_eq!(page.field("name"), "green");
    assert_eq!(page.toasts().len(), 1);
}

/// The settings are others by now: the list comes anew, and what was typed
/// for those that are still there stays.
#[test]
fn a_setting_that_changed_is_a_toast_and_the_rest_stays() {
    for fault in [PluginSettingFault::Unknown, PluginSettingFault::Kind] {
        let mut page = page();
        page.types("name", "red");
        page.types("chips", "70");
        page.save();
        let (save, _) = page.saved();
        page.save_ends(save, Err(refuses("name", fault)));
        let says = "Could not save the settings of Music. \
                    It was changed in the meantime. Look again and retry.";
        assert_eq!(page.toasts(), [says]);
        assert!(page.row("name").fault_text().is_none());
        assert!(page.asked.iter().any(is_list));
        let rest = all().into_iter().skip(1).collect();
        page.now_has(with_settings(MUSIC, rest));
        page.save();
        assert_eq!(page.saved().1, [change("chips", "70")]);
    }
}

/// Nobody knows whether the party has it: the change stays, and the same can
/// be sent again.
#[test]
fn a_lost_answer_leaves_the_change_to_be_sent_again() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(RequestError::Disconnected));
    assert_eq!(page.toasts().len(), 1);
    assert_eq!(page.field("name"), "red");
    assert!(!page.settings().unwrap().saving, "it is over");
    page.save();
    assert_eq!(page.saved().1, [change("name", "red")]);
}

/// The party had it all the same: the next list says so.
#[test]
fn a_change_that_came_without_its_answer_is_none_by_the_next_list() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(RequestError::Disconnected));
    page.now_has(with("name", |name| name.value = "red".to_owned()));
    assert_eq!(page.unsaved(), None);
    let plugins = &page.view.admin.plugins;
    assert!(plugins.draft(SessionKey(1), MUSIC).is_none());
}

/// The answer is for the plugin it was asked for, whatever is on show.
#[test]
fn an_answer_does_not_touch_another_plugin() {
    let mut page = Page::with(&[music(), with_settings(POKER, all())]);
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.press(PluginCommand::Select(POKER.to_owned()));
    page.save_ends(save, Ok(()));
    assert_eq!(page.field("name"), "blue");
    assert_eq!(page.unsaved(), None);
}

#[test]
fn a_refusal_for_a_plugin_that_is_not_on_show_is_a_toast_that_names_it() {
    let mut page = Page::with(&[music(), with_settings(POKER, all())]);
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.press(PluginCommand::Select(POKER.to_owned()));
    page.save_ends(save, Err(refuses("name", PluginSettingFault::NotALine)));
    assert!(page.toasts()[0].starts_with("Could not save the settings of Music."));
    assert!(page.row("name").fault_text().is_none());
    assert!(page.settings().unwrap().focus.is_none());
}

/// An answer that comes twice, or after the session is over, is for nobody.
#[test]
fn an_answer_nobody_waits_for_says_nothing() {
    let mut page = page();
    page.types("name", "red");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Ok(()));
    page.types("name", "green");
    page.save_ends(save, Err(RequestError::Disconnected));
    page.save_ends(SaveNumber(99), Err(RequestError::Disconnected));
    assert!(page.toasts().is_empty());
    assert_eq!(page.field("name"), "green");
}

/// The page was left meanwhile: what the party does not take is there when it
/// is opened again, and the keyboard goes nowhere.
#[test]
fn a_refusal_while_the_page_is_not_open_waits_in_it() {
    let mut page = page();
    page.types("chips", "70");
    page.save();
    let (save, _) = page.saved();
    page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
    page.save_ends(save, Err(refuses("chips", PluginSettingFault::NotAStep)));
    assert_eq!(page.toasts().len(), 1);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[music()]);
    assert!(page.row("chips").is_wrong());
    assert!(page.settings().unwrap().focus.is_none());
}

/// The request cannot be sent at all: it is over at once.
#[test]
fn a_save_that_is_not_asked_is_over() {
    let mut page = page();
    page.types("name", "red");
    let effects = page.save();
    page.view.not_asked(&effects);
    assert!(!page.settings().unwrap().saving);
    assert_eq!(page.field("name"), "red");
}
