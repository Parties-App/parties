//! What is typed into the settings of a plugin, until it is saved or dropped.

use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{
    PluginSetting, PluginSettingFault, PluginSettingKind as Kind, PluginState,
};

use super::super::super::super::testing::plugins::{setting, with_settings};
use super::super::super::super::testing::{EVERYONE, role, table};
use super::super::super::super::view::Owned;
use super::*;
use crate::fixtures::party_plugins::edit;
use crate::live::effect::SaveNumber;
use crate::model::{PluginSettings, SettingName, SettingRow, SettingsUnsaved};
use parties_perm::Permissions;

mod answers;
mod compared;
mod drafts;
mod lists;
mod roles;
mod secrets;

const KEYS: [&str; 5] = ["name", "chips", "open", "pace", "token"];

/// Two roles of the party.
const HOSTS: u64 = 71;
const GUESTS: u64 = 72;

fn has_roles(page: &mut Page, ids: &[u64]) {
    let named = ids.iter().enumerate().map(|(place, id)| {
        let position = u32::try_from(place).expect("a few") + 1;
        role(*id, &format!("role {id}"), position, Permissions::EMPTY)
    });
    let everyone = role(EVERYONE, "everyone", 0, Permissions::EMPTY);
    let roles = named.chain([everyone]).collect();
    data(&mut page.sources).roles = table(roles, |role| role.id);
}

/// One of each kind, all of them saved.
fn all() -> Vec<PluginSetting> {
    vec![
        setting("name", Kind::Text, "blue"),
        setting("chips", Kind::Number, "50"),
        setting("open", Kind::Toggle, "true"),
        setting("pace", Kind::Choice, "calm"),
        setting("token", Kind::Secret, ""),
    ]
}

fn music() -> ListedPlugin {
    let mut music = with_settings(MUSIC, all());
    music.info.name = "Music".to_owned();
    music
}

/// The plugin while the party reads it.
fn read() -> ListedPlugin {
    let mut read = with_settings(MUSIC, Vec::new());
    read.info.state = PluginState::Checking as i32;
    read
}

/// The page with Music on show, and Poker after it.
fn page() -> Page {
    Page::with(&[music(), listed(POKER, "Poker")])
}

fn name(key: &str) -> SettingName {
    SettingName {
        plugin: MUSIC.to_owned(),
        key: key.to_owned(),
    }
}

impl Page {
    fn settings(&self) -> Option<PluginSettings> {
        self.shown().settings().cloned()
    }

    fn row(&self, key: &str) -> SettingRow {
        let settings = self.settings().expect("it has settings");
        settings.row(key).cloned().expect("it has this setting")
    }

    /// What stands in the field.
    fn field(&self, key: &str) -> String {
        self.row(key).text.to_string()
    }

    /// Types into a field, as the toolkit does: the core hears of it in its
    /// next turn, which something else begins.
    fn types(&mut self, key: &str, text: &str) {
        let before = self.state();
        let mut after = before.clone();
        edit(&mut after, |page| {
            let chosen = page.chosen.as_mut();
            let settings = chosen.and_then(|chosen| chosen.settings.as_mut());
            let rows = &mut settings.expect("it has settings").rows;
            let row = rows.iter_mut().find(|row| row.key == key);
            let row = row.expect("it has this setting");
            *row = row.clone().with_text(text);
        });
        let mut seen = Owned::of(&before);
        self.view.absorb(&mut seen, Owned::of(&after));
    }

    fn save(&mut self) -> Vec<Effect> {
        self.press(PluginCommand::SaveSettings(MUSIC.to_owned()))
    }

    /// The save that is on its way: its number, and what it changes, by key.
    fn saved(&mut self) -> (SaveNumber, Vec<(String, Option<String>)>) {
        let PluginCall::Configure { save, changes, .. } = self.change().call else {
            panic!("no save");
        };
        let changes = changes.into_iter().map(|change| {
            let value = match &change.value {
                None => None,
                Some(Value::Text(text)) => Some(text.clone()),
                Some(Value::Secret(secret)) => Some(format!("secret {}", secret.value)),
            };
            (change.key, value)
        });
        (save, changes.collect())
    }

    fn save_ends(&mut self, save: SaveNumber, result: Result<(), RequestError>) {
        let plugin = named(&music().info);
        let done = PluginDone::Configured {
            plugin,
            save,
            result,
        };
        self.done(SessionKey(1), done);
    }

    fn unsaved(&self) -> Option<SettingsUnsaved> {
        self.settings()?.unsaved()
    }

    /// The party has this plugin in the next list.
    fn now_has(&mut self, plugin: ListedPlugin) {
        if !self.asked.iter().any(is_list) {
            self.wait(11);
        }
        self.lists(&[plugin, listed(POKER, "Poker")]);
    }
}

fn change(key: &str, value: &str) -> (String, Option<String>) {
    (key.to_owned(), Some(value.to_owned()))
}

/// The settings of [`all`], one of them changed.
fn with(key: &str, edit: impl FnOnce(&mut PluginSetting)) -> ListedPlugin {
    let mut settings = all();
    let setting = settings.iter_mut().find(|setting| setting.key == key);
    edit(setting.expect("it has this setting"));
    with_settings(MUSIC, settings)
}

fn refuses(key: &str, fault: PluginSettingFault) -> RequestError {
    RequestError::RefusedSetting {
        key: key.to_owned(),
        fault,
        message: "no".to_owned(),
    }
}
