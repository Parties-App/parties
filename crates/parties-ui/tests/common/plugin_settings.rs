//! The page "Plugins" with the settings of the plugin of the fixtures, and what
//! is done to them.

use parties_ui::{
    ShellModel,
    fixtures::{
        Pictures,
        party_plugins::{edit_settings, glass_plugin_settings},
    },
    model::{PluginSettings, SettingRow, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

use super::Harness;

pub const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
pub const SECRET: &str = "swordfish";

// The settings of the fixtures, by their place.
pub const TABLE: &str = "plugin-setting-0-input";
pub const CHIPS: &str = "plugin-setting-1-input";
pub const WATCHING: &str = "plugin-setting-2-switch";
pub const PACE: &str = "plugin-setting-3-field";
pub const DEALERS: &str = "plugin-setting-4-choose";
pub const REPLACE: &str = "plugin-setting-5-replace";
pub const RANKING: &str = "plugin-setting-5-input";

pub fn page() -> ShellState {
    glass_plugin_settings(&Pictures::none())
}

pub fn at((width, height): (u32, u32), state: ShellState) -> Harness {
    Harness::on_model_in(ShellModel::new(state), false, (width, height))
}

pub fn settings(shell: &Harness) -> PluginSettings {
    let state = shell.model.snapshot();
    let settings = state.party_admin.plugins.settings();
    settings.expect("it has settings").clone()
}

pub fn row(shell: &Harness, key: &str) -> SettingRow {
    settings(shell).row(key).expect("this setting").clone()
}

pub fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..80 {
        if shell.focused().as_deref() == Some(id) {
            return;
        }
        shell.key("Tab");
    }
    panic!("Tab does not come to {id}");
}

/// The keyboard is in the field, and what it held is gone.
pub fn empty(shell: &mut Harness, id: &str) {
    tab_to(shell, id);
    edit_key(shell, "a");
    shell.key("Delete");
}

/// Ctrl and `key`, or Command where that is the key of the system.
pub fn edit_key(shell: &mut Harness, key: &str) {
    let apple = cfg!(target_os = "macos");
    let code = format!("Key{}", key.to_uppercase());
    let key = key.to_owned();
    let (tree, ctrl, command) = (&mut shell.tree, !apple, apple);
    tree.key_down_with_meta(key.clone(), code.clone(), false, ctrl, false, command);
    tree.key_up_with_meta(key, code, false, ctrl, false, command);
    shell.pass();
}

/// The owner of the state has another one, made from what the window holds,
/// while the user goes on: as the client on another thread does it.
pub fn turns(
    shell: &mut Harness,
    meanwhile: impl FnOnce(&mut Harness),
    change: impl FnOnce(&mut PluginSettings),
) {
    let base = shell.model.snapshot();
    let mut state = base.clone();
    edit_settings(&mut state, change);
    meanwhile(shell);
    shell.model.apply_over(&base, state);
    shell.pass();
}

pub fn replaced(settings: &mut PluginSettings) {
    let row = settings.rows.iter_mut().find(|row| row.key == "ranking");
    row.expect("the secret").is_replaced = true;
}
