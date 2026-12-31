//! The list of the plugins: what `ListPlugins` is answered with.

use super::{
    PluginError, check_capabilities, check_commands, check_hash, check_id, count, present, within,
};
use crate::limits::{
    MAX_NAME_CHARS, MAX_PLUGIN_CAPABILITY_LEN, MAX_PLUGIN_CHANNELS, MAX_PLUGIN_CHOICES,
    MAX_PLUGIN_ID_LEN, MAX_PLUGIN_SETTING_KEY_LEN, MAX_PLUGIN_SETTING_LEN, MAX_PLUGIN_SETTINGS,
    MAX_PLUGIN_VERSION_LEN, MAX_PLUGINS,
};
use crate::v2::plugin_entry::Kind;
use crate::v2::{ApprovePlugin, PluginCause, PluginEntry, PluginInfo, PluginPage, PluginSetting};

/// The longest text of a list that is for people, in bytes: 200 characters
/// in any script (21 section 3).
const MAX_WORDS_LEN: usize = 200 * 4;

/// The longest name of a plugin or publisher, in bytes.
const MAX_NAME_LEN: usize = MAX_NAME_CHARS * 4;

/// How many kinds of channels a plugin can name: more than there are, for a
/// client that is older than the server.
const MAX_CHANNEL_KINDS: usize = 16;

/// A plugin of the list with its settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedPlugin {
    /// The plugin.
    pub info: PluginInfo,
    /// Its settings, in the order of the manifest.
    pub settings: Vec<PluginSetting>,
}

impl ListedPlugin {
    /// The request that approves what the plugin asks for, as it is listed here
    /// and not as it may be by now.
    #[must_use]
    pub fn approval(&self) -> ApprovePlugin {
        let abilities = self.info.abilities.iter();
        ApprovePlugin {
            plugin_id: self.info.id.clone(),
            version: self.info.version.clone(),
            capabilities: abilities.map(|one| one.capability.clone()).collect(),
            sha512: self.info.sha512.clone(),
        }
    }
}

/// Whether the server turned all plugins off because it ended again and again,
/// and one of them is off for that still.
#[must_use]
pub fn turned_all_off(plugins: &[ListedPlugin]) -> bool {
    let mut plugins = plugins.iter();
    plugins.any(|plugin| plugin.info.cause() == PluginCause::EndedOften)
}

/// The page of `ListPlugins` for these plugins.
#[must_use]
pub fn page(plugins: Vec<ListedPlugin>) -> PluginPage {
    let entries = plugins.into_iter().flat_map(|plugin| {
        let settings = plugin.settings.into_iter().map(Kind::Setting);
        core::iter::once(Kind::Plugin(plugin.info)).chain(settings)
    });
    PluginPage {
        entries: entries
            .map(|kind| PluginEntry { kind: Some(kind) })
            .collect(),
    }
}

/// The plugins of a page. An entry of a kind this version does not know is
/// passed over. A plugin that breaks a rule costs nobody the others: of it
/// only the id is left, in no state, with the rule as the reason.
///
/// # Errors
///
/// A [`PluginError`]: there are too many plugins, or a setting comes before
/// every plugin.
pub fn listed(page: PluginPage) -> Result<Vec<ListedPlugin>, PluginError> {
    let mut plugins: Vec<ListedPlugin> = Vec::new();
    // Whether the last of them keeps the rules so far.
    let mut is_sound = true;
    for entry in page.entries {
        let checked = match entry.kind {
            Some(Kind::Plugin(info)) => {
                count("plugins", plugins.len() + 1, MAX_PLUGINS)?;
                is_sound = true;
                let checked = check_info(&info);
                plugins.push(ListedPlugin {
                    info,
                    settings: Vec::new(),
                });
                checked
            }
            Some(Kind::Setting(setting)) => {
                let plugin = plugins.last_mut().ok_or(PluginError::Stray)?;
                if !is_sound {
                    continue;
                }
                let checked = check_setting(&setting);
                plugin.settings.push(setting);
                checked.and_then(|()| count("settings", plugin.settings.len(), MAX_PLUGIN_SETTINGS))
            }
            None => continue,
        };
        if let (Err(error), Some(plugin)) = (checked, plugins.last_mut()) {
            is_sound = false;
            *plugin = unsound(&plugin.info, error);
        }
    }
    Ok(plugins)
}

/// What is left of a plugin that breaks a rule.
fn unsound(info: &PluginInfo, error: PluginError) -> ListedPlugin {
    let id = &info.id[..info.id.floor_char_boundary(MAX_PLUGIN_ID_LEN)];
    ListedPlugin {
        info: PluginInfo {
            id: id.to_owned(),
            enabled: info.enabled,
            reason: format!("this program cannot read what the server says of it: {error}"),
            ..PluginInfo::default()
        },
        settings: Vec::new(),
    }
}

fn check_info(info: &PluginInfo) -> Result<(), PluginError> {
    check_id(&info.id)?;
    within("the version", &info.version, MAX_PLUGIN_VERSION_LEN)?;
    within("the name", &info.name, MAX_NAME_LEN)?;
    within("the summary", &info.summary, MAX_WORDS_LEN)?;
    within("the notice", &info.notice, MAX_WORDS_LEN)?;
    within("the publisher", &info.publisher, MAX_NAME_LEN)?;
    within("the reason", &info.reason, MAX_WORDS_LEN)?;
    // There is none of a plugin that broke a rule on its way here.
    if !info.sha512.is_empty() {
        check_hash(&info.sha512)?;
    }
    check_capabilities(info.abilities.iter().map(|one| one.capability.as_str()))?;
    for ability in &info.abilities {
        check_commands(&ability.commands)?;
        let host = ability.network.as_ref().map_or("", |reach| &reach.host);
        within("a place in the network", host, MAX_PLUGIN_CAPABILITY_LEN)?;
    }
    count(
        "kinds of channels",
        info.channel_kinds.len(),
        MAX_CHANNEL_KINDS,
    )?;
    count("channels", info.channel_ids.len(), MAX_PLUGIN_CHANNELS)
}

fn check_setting(setting: &PluginSetting) -> Result<(), PluginError> {
    present(
        "the key of a setting",
        &setting.key,
        MAX_PLUGIN_SETTING_KEY_LEN,
    )?;
    within("the label of a setting", &setting.label, MAX_WORDS_LEN)?;
    within("the hint of a setting", &setting.hint, MAX_WORDS_LEN)?;
    within(
        "the value of a setting",
        &setting.value,
        MAX_PLUGIN_SETTING_LEN,
    )?;
    count("choices", setting.choices.len(), MAX_PLUGIN_CHOICES)?;
    if ![setting.least, setting.most, setting.step]
        .iter()
        .all(|number| number.is_finite())
    {
        return Err(PluginError::NotFinite);
    }
    for choice in &setting.choices {
        present("a choice", &choice.value, MAX_PLUGIN_SETTING_KEY_LEN)?;
        within("the label of a choice", &choice.label, MAX_WORDS_LEN)?;
    }
    Ok(())
}
