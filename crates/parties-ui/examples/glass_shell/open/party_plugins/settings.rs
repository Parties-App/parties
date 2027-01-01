//! What can be set of a plugin, for `--open`.

use parties_ui::{
    Command, ShellModel,
    commands::PluginCommand,
    fixtures::{
        Pictures,
        party_plugins::{
            POKER, edit_settings, glass_plugin_settings, glass_plugin_settings_changed,
            glass_plugin_settings_missing, glass_plugin_settings_wrong,
        },
    },
    model::{SettingName, ShellState},
};

/// Another secret is typed in place of the one there is.
fn replacing_the_secret(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugin_settings(pictures);
    edit_settings(&mut state, |settings| {
        let mut rows = settings.rows.iter_mut();
        if let Some(row) = rows.find(|row| row.key == "ranking") {
            *row = row.clone().with_text("a made-up key");
            row.is_replaced = true;
        }
    });
    state
}

/// Opens what `name` says about the settings of a plugin. Whether there is
/// such a thing.
pub fn open(model: &ShellModel, name: &str) -> bool {
    let pictures = super::super::pictures();
    let setting = |key: &str| SettingName {
        plugin: POKER.to_owned(),
        key: key.to_owned(),
    };
    let (state, opened) = match name {
        "party-plugins-settings" => (glass_plugin_settings(&pictures), None),
        "party-plugins-settings-changed" => (glass_plugin_settings_changed(&pictures), None),
        "party-plugins-settings-wrong" => (glass_plugin_settings_wrong(&pictures), None),
        "party-plugins-settings-missing" => (glass_plugin_settings_missing(&pictures), None),
        "party-plugins-settings-secret" => (replacing_the_secret(&pictures), None),
        "party-plugins-settings-roles" => (
            glass_plugin_settings(&pictures),
            Some(PluginCommand::ChooseRoles(setting("dealers"))),
        ),
        _ => return false,
    };
    model.apply(state);
    if let Some(command) = opened {
        model.dispatch(Command::Plugins(command));
    }
    true
}
