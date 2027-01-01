//! What is changed waits, goes out with "Save changes" and nothing else with
//! it, and belongs to the plugin it was made for.

use super::*;
use parties_proto::limits::{MAX_PLUGIN_SETTING_CHARS, MAX_PLUGIN_SETTINGS};

#[test]
fn nothing_is_changed_at_first_and_a_save_asks_for_nothing() {
    let mut page = page();
    let keys: Vec<String> = page
        .settings()
        .unwrap()
        .rows
        .iter()
        .map(|row| row.key.clone())
        .collect();
    assert_eq!(keys, KEYS);
    assert_eq!(page.unsaved(), None);
    assert!(page.save().is_empty());
    assert!(page.asked.is_empty());
}

#[test]
fn a_save_sends_what_was_changed_and_nothing_else() {
    let mut page = page();
    page.types("name", " red ");
    page.types("chips", "");
    page.press(PluginCommand::TurnSetting {
        setting: name("open"),
        on: false,
    });
    page.press(PluginCommand::OpenChoices(name("pace")));
    page.go(Command::ChooseListOption(1));
    page.types("token", "");
    assert!(page.asked.is_empty(), "they wait: {:?}", page.asked);
    page.save();
    let (_, changes) = page.saved();
    let expected = vec![
        change("name", "red"),
        ("chips".to_owned(), None),
        change("open", "false"),
        change("pace", "quick"),
    ];
    assert_eq!(changes, expected);
}

#[test]
fn what_is_put_back_is_no_change() {
    let mut page = page();
    page.types("name", "red");
    page.types("name", "blue");
    for on in [false, true] {
        let setting = name("open");
        page.press(PluginCommand::TurnSetting { setting, on });
    }
    assert_eq!(page.unsaved(), None);
    assert!(
        page.view
            .admin
            .plugins
            .draft(SessionKey(1), MUSIC)
            .is_none()
    );
}

#[test]
fn reset_shows_what_the_party_has() {
    let mut page = page();
    page.types("name", "red");
    page.press(PluginCommand::ReplaceSecret(name("token")));
    page.types("token", "swordfish");
    page.press(PluginCommand::ResetSettings(MUSIC.to_owned()));
    assert_eq!(page.field("name"), "blue");
    assert!(page.field("token").is_empty() && !page.row("token").is_replaced);
    assert_eq!(page.unsaved(), None);
    page.save();
    assert!(page.asked.is_empty());
}

/// As a changed role is: it is there when the page is opened again.
#[test]
fn the_page_can_be_left_and_the_changes_wait() {
    let mut page = Page::with(&[listed(POKER, "Poker"), music()]);
    page.press(PluginCommand::Select(MUSIC.to_owned()));
    page.types("name", "red");
    page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
    assert!(page.settings().is_none());
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[listed(POKER, "Poker"), music()]);
    // The first of the list is another one.
    assert_eq!(page.field("name"), "red");
}

#[test]
fn another_plugin_drops_them() {
    let mut page = page();
    page.types("name", "red");
    page.press(PluginCommand::Select(POKER.to_owned()));
    assert!(page.settings().is_none());
    page.press(PluginCommand::Select(MUSIC.to_owned()));
    assert_eq!(page.field("name"), "blue");
    assert_eq!(page.unsaved(), None);
    // The one that is on show already is no other.
    page.types("name", "red");
    page.press(PluginCommand::Select(MUSIC.to_owned()));
    assert_eq!(page.field("name"), "red");
}

#[test]
fn what_is_pressed_of_a_plugin_that_is_not_on_show_does_nothing() {
    let mut page = Page::with(&[music(), with_settings(POKER, all())]);
    page.types("name", "red");
    page.press(PluginCommand::Select(POKER.to_owned()));
    for command in [
        PluginCommand::SaveSettings(MUSIC.to_owned()),
        PluginCommand::ResetSettings(MUSIC.to_owned()),
        PluginCommand::LeaveSetting(name("name")),
        PluginCommand::ReplaceSecret(name("token")),
        PluginCommand::OpenChoices(name("pace")),
        PluginCommand::ChooseRoles(name("pace")),
        PluginCommand::TurnSetting {
            setting: name("open"),
            on: false,
        },
    ] {
        page.press(command);
    }
    assert!(page.asked.is_empty());
    assert_eq!(page.unsaved(), None);
    assert!(page.view.open_list.is_none() && page.view.prompt.is_none());
}

/// Two parties with the same plugin: what is typed for one is not of the
/// other, and does not come back.
#[test]
fn another_party_drops_them() {
    let mut page = Page::with(&[music()]);
    let mut films = with_plugins(true).sessions.remove(0);
    films.key = SessionKey(2);
    films.party = Some(2);
    page.sources.sessions.push(films);
    let record = crate::live::testing::record(2, "Film Club");
    page.sources.client.parties.push(record);
    page.types("name", "red");
    for party in [2, 1] {
        page.go(Command::ShowView(View::Party(PartyId(party))));
        page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
        page.lists(&[music()]);
        assert_eq!(page.field("name"), "blue", "in party {party}");
    }
    // Also when nobody looked at the settings of the other.
    page.types("name", "red");
    for party in [2, 1] {
        page.go(Command::ShowView(View::Party(PartyId(party))));
    }
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[music()]);
    assert_eq!(page.field("name"), "blue");
}

#[test]
fn they_go_with_the_permission_and_with_the_session() {
    type Ends = fn(&mut Page);
    let ends: [Ends; 2] = [
        |page| {
            let party = data(&mut page.sources);
            party.owner_id = 0;
            party.server_permissions = parties_perm::Permissions::EMPTY;
        },
        |page| page.sources.sessions.clear(),
    ];
    for end in ends {
        let mut page = page();
        page.types("name", "red");
        end(&mut page);
        page.turn();
        assert!(
            page.view
                .admin
                .plugins
                .draft(SessionKey(1), MUSIC)
                .is_none()
        );
    }
}

/// A switch that is pressed while the server reads the plugin, or a field
/// whose letter comes late: it is not taken and not sent.
#[test]
fn nothing_is_changed_while_the_plugin_is_read() {
    let mut plugin = music();
    plugin.info.state = PluginState::Checking as i32;
    let mut page = Page::with(&[plugin]);
    assert!(page.settings().unwrap().rests);
    page.press(PluginCommand::TurnSetting {
        setting: name("open"),
        on: false,
    });
    page.press(PluginCommand::ReplaceSecret(name("token")));
    page.save();
    assert!(page.asked.is_empty());
    assert_eq!(page.unsaved(), None);
    assert!(!page.row("token").is_replaced);
}

/// The number is written as the party keeps it, once the field is left.
#[test]
fn a_field_that_says_the_same_in_other_words_says_it_as_the_party_does() {
    let mut page = page();
    page.types("chips", "050.0");
    assert_eq!(page.unsaved(), None);
    assert_eq!(page.field("chips"), "050.0", "while it is typed");
    page.press(PluginCommand::LeaveSetting(name("chips")));
    assert_eq!(page.field("chips"), "50");
}

#[test]
fn what_is_wrong_is_said_when_the_field_is_left_and_goes_with_the_next_letter() {
    let mut page = page();
    page.types("chips", "500");
    assert!(
        page.row("chips").fault_text().is_none(),
        "while it is typed"
    );
    page.press(PluginCommand::LeaveSetting(name("chips")));
    let says = page.row("chips").fault_text();
    assert_eq!(says.as_deref(), Some("From 0 to 100."));
    assert!(matches!(page.unsaved(), Some(SettingsUnsaved::Problem(_))));
    page.types("chips", "50");
    assert!(page.row("chips").fault_text().is_none());
}

/// "Save changes" checks all of it first: nothing is asked, and the keyboard
/// goes to the first that is wrong.
#[test]
fn a_save_says_what_is_wrong_and_sends_nothing() {
    let mut page = page();
    page.types("name", "a name that is longer than it may be");
    page.types("chips", "many");
    page.save();
    assert!(page.asked.is_empty());
    let wrong = |key: &str| page.row(key).fault_text();
    assert_eq!(wrong("name").as_deref(), Some("20 characters at most."));
    assert_eq!(wrong("chips").as_deref(), Some("This is not a number."));
    let focus = |page: &Page| page.settings().unwrap().focus.unwrap();
    assert_eq!(focus(&page).key, "name");
    let before = focus(&page).number;
    page.types("name", "red");
    page.save();
    assert!(page.asked.is_empty());
    assert_eq!(focus(&page).key, "chips");
    assert!(focus(&page).number > before);
}

/// The plugin that was just added does not take the page from what is typed.
#[test]
fn a_plugin_that_was_added_waits_in_the_list() {
    let mut page = page();
    page.types("name", "red");
    page.view
        .admin
        .plugins
        .adding
        .is_added(SessionKey(1), POKER.to_owned());
    page.now_has(music());
    assert_eq!(page.field("name"), "red");
    page.press(PluginCommand::ResetSettings(MUSIC.to_owned()));
    page.now_has(music());
    assert_eq!(page.field("name"), "blue", "it does not come later either");
}

/// What is wrong with all of them together no field says: the bar does, and
/// "Save" is at rest. A save that comes another way, from a shortcut or a
/// test, sends nothing either.
#[test]
fn what_is_too_much_for_one_request_is_not_sent() {
    let long = "\u{1f3b2}".repeat(MAX_PLUGIN_SETTING_CHARS);
    let most = u32::try_from(MAX_PLUGIN_SETTING_CHARS).expect("it is small");
    let keys: Vec<String> = (0..MAX_PLUGIN_SETTINGS)
        .map(|place| format!("text-{place}"))
        .collect();
    let texts = keys.iter().map(|key| {
        let mut text = setting(key, Kind::Text, "");
        text.most_chars = most;
        text
    });
    let mut page = Page::with(&[with_settings(MUSIC, texts.collect())]);
    for key in &keys {
        page.types(key, &long);
    }
    assert!(matches!(page.unsaved(), Some(SettingsUnsaved::Problem(_))));
    page.save();
    assert!(page.asked.iter().all(is_list), "nothing is sent");
    let settings = page.settings().unwrap();
    assert!(!settings.saving);
    assert!(settings.rows.iter().all(|row| !row.is_wrong()));
    // With fewer it goes.
    for key in &keys[2..] {
        page.types(key, "");
    }
    page.save();
    assert_eq!(page.saved().1.len(), 2);
}
