//! The settings of a plugin in the fixture core: a save is taken at once.

use crate::{
    commands::PluginCommand,
    fixtures::party_plugins::edit_settings as change,
    model::{
        PickMark, PickPurpose, PickRow, Picker, PluginSettings, Prompt, Role, RoleKind,
        SettingChange, SettingFocus, SettingName, SettingRefused, SettingRow, SettingText,
        SettingsUnsaved, ShellState,
    },
};

pub(super) fn handle(state: &mut ShellState, command: PluginCommand) {
    match command {
        PluginCommand::TurnSetting { setting, on } => {
            put(state, &setting.key, &on.to_string());
        }
        PluginCommand::ReplaceSecret(setting) => change(state, |settings| {
            on_row(settings, &setting.key, |row| row.is_replaced = true);
            send_to(settings, &setting.key);
        }),
        PluginCommand::LeaveSetting(setting) => change(state, |settings| {
            on_row(settings, &setting.key, |row| {
                if !check(row) && matches!(row.change(), Ok(None)) && !row.is_replaced {
                    row.text = SettingText::plain(row.saved.as_str());
                }
            });
        }),
        PluginCommand::ResetSettings(_) => change(state, |settings| {
            settings.rows.iter_mut().for_each(rest);
        }),
        PluginCommand::SaveSettings(_) => change(state, save),
        PluginCommand::OpenChoices(setting) => {
            super::super::close_menus(state);
            change(state, |settings| settings.choosing = Some(setting.key));
            let plugins = &state.party_admin.plugins;
            state.open_list = plugins.settings().and_then(PluginSettings::open_list);
        }
        PluginCommand::ChooseRoles(setting) => choose_roles(state, setting),
        _ => {}
    }
}

fn on_row(settings: &mut PluginSettings, key: &str, change: impl FnOnce(&mut SettingRow)) {
    if let Some(row) = settings.rows.iter_mut().find(|row| row.key == key) {
        change(row);
    }
}

fn put(state: &mut ShellState, key: &str, text: &str) {
    change(state, |settings| {
        on_row(settings, key, |row| row.text = SettingText::plain(text));
    });
}

fn send_to(settings: &mut PluginSettings, key: &str) {
    let number = settings.focus.as_ref().map_or(0, |focus| focus.number) + 1;
    settings.focus = Some(SettingFocus {
        number,
        key: key.to_owned(),
    });
}

/// Marks a value that is not one. Whether it did.
fn check(row: &mut SettingRow) -> bool {
    let wrong = row.change().err().map(|error| SettingRefused {
        fault: error.fault(),
        of: row.text.clone(),
    });
    row.refused = wrong;
    row.refused.is_some()
}

/// The field shows what the party has.
fn rest(row: &mut SettingRow) {
    *row = row.clone().with_text(&row.saved.clone());
    row.is_replaced = false;
    row.refused = None;
}

fn save(settings: &mut PluginSettings) {
    let rows = settings.rows.iter_mut();
    let wrong: Vec<String> = rows
        .filter_map(|row| check(row).then(|| row.key.clone()))
        .collect();
    if let Some(first) = wrong.first() {
        send_to(settings, first);
        return;
    }
    if !matches!(settings.unsaved(), Some(SettingsUnsaved::Change(_))) {
        return;
    }
    for row in &mut settings.rows {
        match row.change() {
            Ok(Some(SettingChange::Value(text))) => {
                row.is_set = true;
                row.is_missing = false;
                if !text.is_secret() {
                    row.saved = text.to_string();
                }
            }
            Ok(Some(SettingChange::Default)) => {
                row.is_set = false;
                row.saved.clear();
            }
            _ => {}
        }
        rest(row);
    }
}

/// A choice of the list that is open.
pub(in crate::fixtures::core) fn choose(state: &mut ShellState, index: usize) {
    let settings = state.party_admin.plugins.settings();
    let row = settings.and_then(|settings| settings.row(settings.choosing.as_ref()?));
    let Some((key, value)) = row.and_then(|row| {
        let choice = row.choices().get(index)?;
        Some((row.key.clone(), choice.value.clone()))
    }) else {
        return;
    };
    put(state, &key, &value);
}

fn choose_roles(state: &mut ShellState, setting: SettingName) {
    let settings = state.party_admin.plugins.settings();
    let Some((settings, row)) =
        settings.and_then(|settings| Some((settings, settings.row(&setting.key)?)))
    else {
        return;
    };
    let roles = state.party_admin.roles.list.iter();
    let rows = roles
        .filter(|role| role.kind != RoleKind::Owner)
        .map(|role| PickRow {
            id: role.id.0,
            name: role.name.clone(),
            detail: String::new(),
            mark: PickMark::Role(role.color),
            checked: row.roles.iter().any(|chosen| chosen.id == role.id),
            locked: false,
        });
    state.prompt = Some(Prompt::Pick(Picker {
        rows: rows.collect(),
        purpose: PickPurpose::SettingRoles {
            label: row.label.clone(),
            plugin_name: settings.name.clone(),
            setting,
        },
        search: String::new(),
    }));
}

/// "Done" in the dialog of the roles.
pub(in crate::fixtures::core) fn take_roles(
    state: &mut ShellState,
    setting: &SettingName,
    picker: &Picker,
) {
    let checked = picker.checked();
    let roles = state.party_admin.roles.list.iter();
    let roles: Vec<Role> = (roles.filter(|role| checked.contains(&role.id.0)).cloned()).collect();
    let ids: Vec<String> = roles.iter().map(|role| role.id.0.to_string()).collect();
    change(state, |settings| {
        on_row(settings, &setting.key, |row| {
            row.text = SettingText::plain(ids.join(","));
            row.roles = roles;
            row.refused = None;
        });
    });
}
