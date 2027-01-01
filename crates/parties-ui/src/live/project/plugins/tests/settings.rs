//! How the settings of a plugin are shown, whatever a server says of them.

use parties_proto::v2::{PluginChoice, PluginSetting, PluginSettingKind as Kind, PluginState};

use super::*;
use crate::live::testing::EVERYONE;
use crate::live::testing::plugins::{setting, with_settings};
use crate::model::{PluginSettings, SettingRow};

fn shown(settings: Vec<PluginSetting>) -> Option<PluginSettings> {
    told(true, with_settings(MUSIC, settings)).1.settings
}

fn one(setting: PluginSetting) -> SettingRow {
    shown(vec![setting]).expect("there is one").rows.remove(0)
}

#[test]
fn a_plugin_without_settings_has_none() {
    assert!(shown(Vec::new()).is_none());
}

#[test]
fn the_bounds_of_a_number_stand_behind_its_hint() {
    let with = |hint: &str| {
        let mut number = setting("chips", Kind::Number, "50");
        number.hint = hint.to_owned();
        number.step = 5.0;
        one(number).hint
    };
    let bounds = "Only 0, 5 and so on, up to 100.";
    assert_eq!(with(""), bounds);
    assert_eq!(with("For each."), format!("For each. {bounds}"));
    assert_eq!(with("For each"), format!("For each. {bounds}"));
    assert_eq!(with("For whom?"), format!("For whom? {bounds}"));
    let mut text = setting("name", Kind::Text, "blue");
    text.hint = "For each".to_owned();
    assert_eq!(one(text).hint, "For each", "as the plugin has it");
}

/// The texts come from the plugin: none of them changes how the page is read,
/// and a control that says nothing of itself has its key.
#[test]
fn nothing_of_a_setting_changes_how_the_page_is_read() {
    const TRICKS: &str = "\u{202e}\u{2066}\u{200b}\n\0";
    let trick = |text: &str| format!("{TRICKS}{text}{TRICKS}");
    let mut choice = setting("pace", Kind::Choice, "calm");
    choice.label = trick("Pace");
    choice.hint = trick("How long.");
    choice.choices = [("calm", "Calm"), ("quick", "")]
        .map(|(value, label)| PluginChoice {
            value: value.to_owned(),
            label: trick(label),
        })
        .into();
    let row = one(choice);
    assert_eq!(row.label, "Pace");
    // A sentence keeps the marks that emoji and scripts are written with.
    assert!(row.hint.contains("How long."));
    assert!(!row.hint.contains(['\u{202e}', '\u{2066}', '\n', '\0']));
    let labels: Vec<&str> = row.choices().iter().map(|one| one.label.as_str()).collect();
    assert_eq!(labels, ["Calm", "quick"]);
    assert_eq!(row.choice(), "Calm");
    let mut nameless = setting("pace", Kind::Text, "");
    nameless.label = TRICKS.to_owned();
    assert_eq!(one(nameless).label, "pace");
}

/// A choice the plugin does not have any more: the field shows none.
#[test]
fn a_value_that_is_no_choice_is_shown_as_none() {
    assert_eq!(one(setting("pace", Kind::Choice, "slow")).choice(), "");
}

/// A value that is no list of roles, or has the same twice, is no reason to
/// fail.
#[test]
fn roles_that_are_none_are_shown_as_none() {
    let names = |value: &str| {
        let row = one(setting("dealers", Kind::Roles, value));
        (row.roles.len(), row.role_gone)
    };
    assert_eq!(names(""), (0, false));
    assert_eq!(names(&EVERYONE.to_string()), (1, false));
    assert_eq!(names("99999"), (0, true));
    assert_eq!(names("x,,99999999999999999999999"), (0, false));
}

/// Also what a server sends that has read nothing yet.
#[test]
fn the_settings_rest_while_the_plugin_is_read() {
    let mut plugin = with_settings(MUSIC, vec![setting("name", Kind::Text, "blue")]);
    for (state, rests) in [
        (PluginState::Checking, true),
        (PluginState::Running, false),
        (PluginState::NeedsSettings, false),
        (PluginState::Off, false),
    ] {
        plugin.info.state = state as i32;
        let settings = told(true, plugin.clone()).1.settings;
        assert_eq!(settings.expect("there is one").rests, rests, "{state:?}");
    }
}

/// Who manages the party and does not own it can set them as well.
#[test]
fn a_manager_has_them_too() {
    let plugin = with_settings(MUSIC, vec![setting("name", Kind::Text, "blue")]);
    let settings = told(false, plugin).1.settings.expect("there is one");
    assert!(!settings.rests);
}
