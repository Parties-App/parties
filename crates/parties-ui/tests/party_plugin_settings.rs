//! Headless tests of the settings of a plugin: their controls, and the bar
//! under the page.

mod common;

use common::{
    Harness, close,
    key::type_text,
    plugin_settings::{
        CHIPS, DEALERS, PACE, RANKING, REPLACE, SECRET, SMALLEST, TABLE, WATCHING, at, empty, page,
        replaced, row, tab_to, turns,
    },
};
use parties_plugin_api::manifest::SettingKind;
use parties_proto::v2::PluginSettingFault;
use parties_ui::{
    fixtures::{
        Pictures,
        party_plugins::{
            edit_settings, glass_plugin_settings_missing, glass_plugin_settings_wrong,
        },
    },
    model::{PluginSettings, SettingFocus, SettingRefused},
};

// --- The controls ---

#[test]
fn every_kind_has_its_control() {
    let mut shell = Harness::with(page());
    for field in ["plugin-setting-0-field", "plugin-setting-1-field", PACE] {
        let (_, _, width, height) = shell.bounds(field);
        assert!(close(width, 220.0) && close(height, 44.0), "{field}");
    }
    assert!(shell.exists(WATCHING) && shell.exists(DEALERS) && shell.exists(REPLACE));
    assert!(!shell.exists(RANKING));
    assert_eq!(shell.text("plugin-setting-5-set"), "There is one");
    assert_eq!(shell.text("plugin-setting-4-more"), "+1");
    assert_eq!(shell.text("plugin-setting-1-hint"), "From 10 to 10000.");
    assert_eq!(shell.text("plugin-setting-0-label"), "Name of the table");
    // All controls end at the same line, as the switch in the head does.
    let end = |shell: &mut Harness, id: &str| {
        let (x, _, width, _) = shell.bounds(id);
        x + width
    };
    let edge = end(&mut shell, "plugin-switch");
    for id in ["plugin-setting-0-field", WATCHING, PACE, REPLACE] {
        assert!(close(end(&mut shell, id), edge), "{id}");
    }
}

/// What the bar says follows each letter, and no letter is a command.
#[test]
fn a_change_waits_in_the_bar_until_it_is_saved() {
    let mut shell = Harness::with(page());
    assert!(shell.exists("plugin-settings-saved"));
    empty(&mut shell, TABLE);
    type_text(&mut shell, "Blue");
    let line = |shell: &mut Harness| shell.text("plugin-settings-unsaved-summary");
    assert_eq!(line(&mut shell), "Poker: Name of the table");
    shell.click(WATCHING);
    assert_eq!(line(&mut shell), "Poker: 2 settings");
    assert_eq!(row(&shell, "table").saved, "The green table");
    shell.click("plugin-settings-save");
    assert!(shell.exists("plugin-settings-saved"));
    assert_eq!(row(&shell, "table").saved, "Blue");
    assert_eq!(row(&shell, "watching").saved, "false");
}

#[test]
fn reset_puts_the_fields_back() {
    let mut shell = Harness::with(page());
    empty(&mut shell, TABLE);
    type_text(&mut shell, "Blue");
    shell.click("plugin-settings-reset");
    assert!(shell.exists("plugin-settings-saved"));
    assert_eq!(&*row(&shell, "table").text, "The green table");
}

#[test]
fn a_choice_is_made_from_its_list() {
    let mut shell = Harness::with(page());
    shell.click(PACE);
    let (field, list) = (shell.bounds(PACE), shell.bounds("list-popup"));
    assert!(
        close(list.0, field.0) && list.1 > field.1,
        "under its field"
    );
    assert!(shell.has_class("list-option-1", "selected"));
    // The next press closes it.
    shell.click(PACE);
    shell.pass();
    assert!(shell.model.open_list().is_none());
    shell.click(PACE);
    shell.click("list-option-2");
    assert_eq!(&*row(&shell, "pace").text, "quick");
    assert!(shell.exists("plugin-settings-unsaved"));
}

#[test]
fn roles_are_ticked_in_a_dialog() {
    let mut shell = Harness::with(page());
    shell.click(DEALERS);
    assert!(shell.exists("prompt"));
    shell.click("pick-row-2");
    shell.click("prompt-accept");
    shell.pass();
    assert_eq!(row(&shell, "dealers").roles.len(), 2);
    assert!(!shell.exists("plugin-setting-4-more"));
    assert!(shell.exists("plugin-settings-unsaved"));
}

// --- The bar and what is wrong ---

#[test]
fn what_is_wrong_is_said_when_the_field_is_left() {
    let mut shell = Harness::with(page());
    empty(&mut shell, CHIPS);
    type_text(&mut shell, "5");
    assert!(!shell.exists("plugin-setting-1-wrong"));
    shell.key("Tab");
    assert_eq!(shell.text("plugin-setting-1-wrong"), "From 10 to 10000.");
    let summary = shell.text("plugin-settings-unsaved-summary");
    assert_eq!(summary, "One of the settings is not right.");
    assert!(shell.exists("plugin-settings-save-idle"));
    assert!(!shell.exists("plugin-settings-save"));
    // The next letter is another value.
    tab_to(&mut shell, CHIPS);
    type_text(&mut shell, "0");
    assert!(!shell.exists("plugin-setting-1-wrong"));
    assert!(shell.exists("plugin-settings-save"));
}

/// The longest thing the bar says is said whole, on two lines if need be.
#[test]
fn too_much_text_is_said_whole_in_the_smallest_window() {
    let mut state = page();
    edit_settings(&mut state, |settings| {
        let table = settings.rows[0].clone();
        let long = (0..32).map(|place| {
            let mut row = table.clone().with_text(&"\u{1f3b2}".repeat(1024));
            row.key = format!("table-{place}");
            row.kind = SettingKind::Text {
                most: 1024,
                default: None,
            };
            row
        });
        settings.rows = long.collect();
    });
    let mut shell = at(SMALLEST, state);
    let says = shell.text("plugin-settings-unsaved-summary");
    assert_eq!(
        says,
        "This is too much text to save at once. Shorten some of it."
    );
    let line = shell.bounds("plugin-settings-unsaved-summary");
    let bar = shell.bounds("plugin-settings-bar");
    assert!(line.3 > 30.0, "two lines: {line:?}");
    assert!(line.1 >= bar.1 && line.1 + line.3 <= bar.1 + bar.3);
    assert!(line.0 + line.2 <= shell.bounds("plugin-settings-reset").0);
    assert!(shell.exists("plugin-settings-save-idle"));
}

/// The press that saves takes the keyboard from the field as every click
/// does; the field that is wrong gets it all the same, and comes into view.
#[test]
fn the_keyboard_goes_to_the_field_the_party_refused() {
    let mut shell = at(SMALLEST, page());
    empty(&mut shell, TABLE);
    type_text(&mut shell, "Blue");
    let before = shell.bounds("plugin-setting-5");
    turns(
        &mut shell,
        |shell| shell.click("plugin-settings-reset"),
        |settings| {
            replaced(settings);
            let row = settings.rows.iter_mut().find(|row| row.key == "ranking");
            let row = row.expect("the secret");
            *row = row.clone().with_text(SECRET);
            row.refused = Some(SettingRefused {
                fault: PluginSettingFault::NotALine,
                of: row.text.clone(),
            });
            settings.focus = Some(SettingFocus {
                number: 1,
                key: row.key.clone(),
            });
        },
    );
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some(RANKING));
    let says = shell.text("plugin-setting-5-wrong");
    assert_eq!(says, "One line of plain text, please.");
    let (card, field) = (shell.bounds("plugin-detail"), shell.bounds(RANKING));
    assert!(before.1 > card.1 + card.3, "it was out of view");
    assert!(field.1 >= card.1 && field.1 + field.3 <= card.1 + card.3);
}

/// A page that is opened again does not take the keyboard for what was said
/// before.
#[test]
fn a_keyboard_that_was_sent_once_is_not_sent_again() {
    let mut state = page();
    edit_settings(&mut state, |settings| {
        settings.focus = Some(SettingFocus {
            number: 4,
            key: "table".to_owned(),
        });
    });
    let shell = Harness::with(state);
    assert_eq!(shell.focused(), None);
}

#[test]
fn a_save_from_the_button_sends_the_keyboard_to_what_is_wrong() {
    let mut shell = Harness::with(page());
    empty(&mut shell, CHIPS);
    type_text(&mut shell, "5");
    // The press is what the field hears of first.
    shell.click("plugin-settings-save");
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some(CHIPS));
    assert!(shell.exists("plugin-setting-1-wrong"));
}

#[test]
fn what_is_missing_says_so_under_its_control() {
    let mut shell = Harness::with(glass_plugin_settings_missing(&Pictures::none()));
    for place in [0, 3, 4, 5] {
        let needed = shell.text(&format!("plugin-setting-{place}-needed"));
        assert_eq!(needed, "It cannot start without this.");
    }
    assert!(!shell.exists("plugin-setting-1-needed"));
    assert!(shell.exists(RANKING), "the empty field and no button");
    assert!(!shell.exists(REPLACE));
    let gone = shell.text("plugin-setting-4-gone");
    assert_eq!(gone, "A role that was chosen here was deleted.");
    assert!(!shell.exists("plugin-setting-4-roles"));
}

/// The plugin is read, or a save is on its way.
#[test]
fn the_settings_rest_with_the_plugin_and_the_save_with_a_save() {
    let mut state = page();
    edit_settings(&mut state, |settings| settings.rests = true);
    let mut shell = Harness::with(state);
    for id in [WATCHING, PACE, DEALERS, REPLACE] {
        shell.click(id);
    }
    assert!(shell.exists("plugin-settings-saved"));
    assert!(shell.model.open_list().is_none() && shell.model.prompt().is_none());
    for _ in 0..40 {
        shell.key("Tab");
        let focused = shell.focused().unwrap_or_default();
        assert!(!focused.starts_with("plugin-setting-"), "{focused}");
    }
    let mut state = glass_plugin_settings_wrong(&Pictures::none());
    edit_settings(&mut state, |settings| {
        settings.saving = true;
        for row in &mut settings.rows {
            row.refused = None;
        }
    });
    let mut shell = Harness::with(state);
    assert!(shell.exists("plugin-settings-save-idle"));
    assert!(shell.exists("plugin-settings-reset"));
}

// --- The client on another thread ---

/// A list comes while somebody types: no letter is lost, wherever the others
/// change.
#[test]
fn what_is_typed_while_a_list_comes_stays() {
    let mut shell = Harness::with(page());
    empty(&mut shell, TABLE);
    turns(
        &mut shell,
        |shell| type_text(shell, "Blue"),
        |settings| {
            let row = &mut settings.rows[1];
            row.saved = "2000".to_owned();
            *row = row.clone().with_text("2000");
        },
    );
    assert_eq!(&*row(&shell, "table").text, "Blue");
    assert_eq!(&*row(&shell, "chips").text, "2000");
    assert_eq!(shell.focused().as_deref(), Some(TABLE));
}

/// The plugin has a setting of another kind under that name by now: what is
/// typed meanwhile was for the one before.
#[test]
fn a_setting_of_another_kind_has_a_field_of_its_own() {
    let mut shell = Harness::with(page());
    empty(&mut shell, CHIPS);
    turns(
        &mut shell,
        |shell| type_text(shell, "71"),
        |settings| settings.rows[1].kind = settings.rows[0].kind.clone(),
    );
    // The one that was typed into is gone, and nobody is in the new one.
    assert_eq!(&*row(&shell, "chips").text, "1000");
}

/// Another plugin with settings of the same names, or the same plugin in
/// another party: nothing of the fields goes over.
#[test]
fn another_plugin_has_fields_of_its_own() {
    type Other = fn(&mut PluginSettings);
    let others: [Other; 2] = [
        |settings| settings.plugin = "org.example.other".to_owned(),
        |settings| settings.party = parties_ui::model::PartyId(2),
    ];
    for other in others {
        let mut shell = Harness::with(page());
        shell.click(REPLACE);
        shell.pass();
        turns(
            &mut shell,
            |shell| {
                type_text(shell, SECRET);
                empty(shell, TABLE);
                type_text(shell, "Blue");
            },
            |settings| {
                other(settings);
                replaced(settings);
            },
        );
        assert_eq!(&*row(&shell, "table").text, "The green table");
        assert!(row(&shell, "ranking").text.is_empty());
        // Nor does the keyboard.
        assert_eq!(shell.focused(), None);
    }
}

// --- Sizes, keys and names ---

/// The field goes under its words where the card is narrow; the switch stays
/// beside them.
#[test]
fn a_field_goes_under_its_words_in_a_narrow_window() {
    for (size, is_under) in [
        ((1440, 900), false),
        ((1172, 720), false),
        ((1171, 720), true),
        (SMALLEST, true),
    ] {
        let mut shell = at(size, page());
        let (words, field) = (
            shell.bounds("plugin-setting-0-label"),
            shell.bounds("plugin-setting-0-field"),
        );
        assert_eq!(field.1 >= words.1 + words.3, is_under, "{size:?}");
        let words = shell.bounds("plugin-setting-2-label");
        assert!(shell.bounds(WATCHING).0 > words.0 + 100.0, "{size:?}");
        let card = shell.bounds("plugin-detail");
        assert!(card.1 + card.3 < shell.bounds("plugin-settings-bar").1);
        let bar = shell.bounds("plugin-settings-bar");
        assert!(bar.1 + bar.3 <= size.1 as f32 - 11.0, "{size:?}: {bar:?}");
    }
}

#[test]
fn tab_goes_through_all_of_them_and_to_the_bar() {
    // What fades out is gone before the next key.
    let mut shell = Harness::moving(page());
    tab_to(&mut shell, TABLE);
    for next in [CHIPS, WATCHING, PACE, DEALERS, REPLACE, "plugin-remove"] {
        shell.key("Tab");
        assert_eq!(shell.focused().as_deref(), Some(next));
    }
    tab_to(&mut shell, WATCHING);
    shell.key(" ");
    tab_to(&mut shell, "plugin-settings-reset");
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("plugin-settings-save"));
    shell.key("Enter");
    assert_eq!(row(&shell, "watching").saved, "false");
    shell.settle();
    // The list of a choice opens, is gone through and closed by keys.
    tab_to(&mut shell, PACE);
    shell.key("Enter");
    shell.key("ArrowDown");
    shell.key("Enter");
    shell.pass();
    assert_eq!(&*row(&shell, "pace").text, "quick");
    assert_eq!(shell.focused().as_deref(), Some(PACE));
}

/// The bar is there only where something can be set.
#[test]
fn a_plugin_without_settings_has_no_bar() {
    let mut shell = Harness::with(page());
    assert!(shell.exists("plugin-settings-bar"));
    shell.click("plugin-row-1");
    shell.pass();
    assert!(!shell.exists("plugin-settings-bar") && !shell.exists("plugin-settings"));
}

#[cfg(feature = "mcp")]
#[test]
fn a_program_can_tell_what_everything_is() {
    let told = |shell: &mut Harness, id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id);
        element.expect("an element").description(what)
    };
    let mut shell = Harness::with(glass_plugin_settings_wrong(&Pictures::none()));
    for (id, name) in [
        (TABLE, "Name of the table"),
        (CHIPS, "Chips to begin with"),
        (WATCHING, "Others may watch"),
        (PACE, "Pace"),
        (DEALERS, "Choose roles Who may open a table"),
    ] {
        let is = told(&mut shell, id, "a11y_name");
        assert_eq!(is.as_deref(), Some(name));
    }
    let is = |shell: &mut Harness, id: &str, what: &str, value: &str| {
        assert_eq!(told(shell, id, what).as_deref(), Some(value), "{id} {what}");
    };
    is(&mut shell, WATCHING, "a11y_role", "switch");
    is(&mut shell, WATCHING, "a11y_checked", "true");
    is(&mut shell, PACE, "a11y_role", "combobox");
    is(&mut shell, PACE, "a11y_expanded", "false");
    is(&mut shell, CHIPS, "a11y_invalid", "true");
    let about = told(&mut shell, TABLE, "a11y_description").expect("more about it");
    assert_eq!(about, "Stands over the cards. 40 characters at most.");
    is(&mut shell, "plugin-setting-0-wrong", "a11y_live", "polite");
    shell.click(PACE);
    is(&mut shell, PACE, "a11y_expanded", "true");
}
