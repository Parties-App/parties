//! The list of the plugins: what `ListPlugins` is answered with.

use bytes::Bytes;

use super::{
    PluginError, check_capabilities, check_commands, check_hash, check_id, check_install, count,
    present, within,
};
use crate::limits::{
    MAX_NAME_CHARS, MAX_PLUGIN_CAPABILITY_LEN, MAX_PLUGIN_CHANNELS, MAX_PLUGIN_CHOICES,
    MAX_PLUGIN_ID_LEN, MAX_PLUGIN_LIST_MEMORY, MAX_PLUGIN_SETTING_KEY_LEN, MAX_PLUGIN_SETTING_LEN,
    MAX_PLUGIN_SETTINGS, MAX_PLUGIN_VERSION_LEN, MAX_PLUGINS, MAX_PLUGINS_INCLUDED,
};
use crate::v2::plugin_entry::Kind;
use crate::v2::{
    ApprovePlugin, InstallPlugin, PluginAbility, PluginCause, PluginEntry, PluginIncluded,
    PluginInfo, PluginPage, PluginSetting,
};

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

/// What `ListPlugins` is answered with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginListing {
    /// The plugins that are installed.
    pub plugins: Vec<ListedPlugin>,
    /// What comes with the server and can be added.
    pub included: Vec<PluginIncluded>,
    /// The server has just started and still reads what it comes with: none of
    /// it is in `included` yet.
    pub is_reading_included: bool,
}

impl From<Vec<ListedPlugin>> for PluginListing {
    fn from(plugins: Vec<ListedPlugin>) -> Self {
        Self {
            plugins,
            ..Self::default()
        }
    }
}

/// The page of `ListPlugins` for these plugins.
#[must_use]
pub fn page(listing: impl Into<PluginListing>) -> PluginPage {
    let PluginListing {
        plugins,
        included,
        is_reading_included,
    } = listing.into();
    let entries = plugins.into_iter().flat_map(|plugin| {
        let settings = plugin.settings.into_iter().map(Kind::Setting);
        core::iter::once(Kind::Plugin(plugin.info)).chain(settings)
    });
    PluginPage {
        entries: entries
            .chain(included.into_iter().map(Kind::Included))
            .map(|kind| PluginEntry { kind: Some(kind) })
            .collect(),
        is_reading_included,
    }
}

/// The plugins of a page. An entry of a kind this version does not know is
/// passed over. A plugin that breaks a rule costs nobody the others: of it
/// only the id is left, in no state, with the rule as the reason. One that comes
/// with the server and breaks a rule is left out: nobody could add it.
///
/// # Errors
///
/// A [`PluginError`]: there are too many plugins, or a setting comes before
/// every plugin, or all of it takes more than [`MAX_PLUGIN_LIST_MEMORY`].
pub fn listed(page: PluginPage) -> Result<PluginListing, PluginError> {
    let mut reader = ListReader::default();
    let is_reading_included = page.is_reading_included;
    page.entries
        .into_iter()
        .try_for_each(|entry| reader.push(entry))?;
    Ok(PluginListing {
        is_reading_included,
        ..reader.finish()
    })
}

/// Reads the entries of a list as they come. Each is checked before the next
/// one is looked at, and what is kept of all of them takes at most
/// [`MAX_PLUGIN_LIST_MEMORY`].
#[derive(Clone, Debug, Default)]
pub(crate) struct ListReader {
    plugins: Vec<ListedPlugin>,
    included: Vec<PluginIncluded>,
    /// Whether the last of the plugins broke a rule.
    is_broken: bool,
    /// What they take in memory, in bytes.
    held: usize,
}

impl ListReader {
    /// The next entry.
    ///
    /// # Errors
    ///
    /// As [`listed`]; or the plugins take more memory than they may. The
    /// reader is then of no further use.
    pub fn push(&mut self, entry: PluginEntry) -> Result<(), PluginError> {
        let broken = match entry.kind {
            Some(Kind::Plugin(info)) => self.plugin(info)?,
            Some(Kind::Setting(setting)) => self.setting(setting)?,
            Some(Kind::Included(included)) => {
                self.included(included)?;
                None
            }
            None => return Ok(()),
        };
        if let (Some(error), Some(plugin)) = (broken, self.plugins.last_mut()) {
            self.is_broken = true;
            self.held -= plugin.memory();
            *plugin = unsound(&plugin.info, error);
            self.held += plugin.memory();
        }
        if self.held > MAX_PLUGIN_LIST_MEMORY {
            return Err(PluginError::TooLong {
                what: "the list in memory",
                len: self.held,
                max: MAX_PLUGIN_LIST_MEMORY,
            });
        }
        Ok(())
    }

    /// The plugins that came.
    pub fn finish(self) -> PluginListing {
        PluginListing {
            plugins: self.plugins,
            included: self.included,
            is_reading_included: false,
        }
    }

    /// Takes a plugin; gives the rule it breaks.
    fn plugin(&mut self, mut info: PluginInfo) -> Result<Option<PluginError>, PluginError> {
        count("plugins", self.plugins.len() + 1, MAX_PLUGINS)?;
        self.is_broken = false;
        let checked = check_info(&info);
        // It is a piece of its frame, and would keep all of that.
        info.sha512 = Bytes::copy_from_slice(&info.sha512);
        let plugin = ListedPlugin {
            info,
            settings: Vec::new(),
        };
        self.held += plugin.memory();
        self.plugins.push(plugin);
        Ok(checked.err())
    }

    /// Takes a setting of the last plugin; gives the rule it breaks. One of a
    /// plugin that broke a rule before is passed over.
    fn setting(&mut self, setting: PluginSetting) -> Result<Option<PluginError>, PluginError> {
        let plugin = self.plugins.last_mut().ok_or(PluginError::Stray)?;
        if self.is_broken {
            return Ok(None);
        }
        let checked = check_setting(&setting);
        self.held += setting_memory(&setting);
        plugin.settings.push(setting);
        let counted = count("settings", plugin.settings.len(), MAX_PLUGIN_SETTINGS);
        Ok(checked.and(counted).err())
    }

    /// Takes one that comes with the server, if it breaks no rule.
    fn included(&mut self, mut included: PluginIncluded) -> Result<(), PluginError> {
        count(
            "plugins that come with the server",
            self.included.len() + 1,
            MAX_PLUGINS_INCLUDED,
        )?;
        if check_included(&included).is_ok() {
            // As in `plugin`.
            included.sha512 = Bytes::copy_from_slice(&included.sha512);
            self.held += included_memory(&included);
            self.included.push(included);
        }
        Ok(())
    }
}

impl ListedPlugin {
    /// What it takes in memory, in bytes.
    fn memory(&self) -> usize {
        let settings: usize = self.settings.iter().map(setting_memory).sum();
        info_memory(&self.info) + settings
    }
}

/// What a plugin takes in memory without its settings, in bytes: what it is
/// itself, and what every text and list of it has reserved.
fn info_memory(info: &PluginInfo) -> usize {
    let PluginInfo {
        id,
        version,
        name,
        summary,
        publisher,
        reason,
        notice,
        ..
    } = info;
    let texts = [id, version, name, summary, publisher, reason, notice].map(String::capacity);
    size_of::<ListedPlugin>()
        + texts.iter().sum::<usize>()
        + info.sha512.len()
        + reserved(&info.channel_ids)
        + reserved(&info.channel_kinds)
        + abilities_memory(&info.abilities)
}

/// As [`info_memory`], of one that comes with the server.
fn included_memory(included: &PluginIncluded) -> usize {
    let PluginIncluded {
        id,
        version,
        name,
        summary,
        publisher,
        ..
    } = included;
    let texts = [id, version, name, summary, publisher].map(String::capacity);
    size_of::<PluginIncluded>()
        + texts.iter().sum::<usize>()
        + included.sha512.len()
        + abilities_memory(&included.abilities)
}

fn abilities_memory(abilities: &Vec<PluginAbility>) -> usize {
    reserved(abilities) + abilities.iter().map(ability_memory).sum::<usize>()
}

fn ability_memory(ability: &PluginAbility) -> usize {
    let commands: usize = ability.commands.iter().map(String::capacity).sum();
    let host = ability.network.as_ref().map_or(0, |at| at.host.capacity());
    ability.capability.capacity() + reserved(&ability.commands) + commands + host
}

/// As [`info_memory`], of a setting.
fn setting_memory(setting: &PluginSetting) -> usize {
    let PluginSetting {
        key,
        label,
        value,
        hint,
        choices,
        ..
    } = setting;
    let texts = [key, label, value, hint].map(String::capacity);
    let of_choices = choices
        .iter()
        .map(|one| one.value.capacity() + one.label.capacity());
    size_of::<PluginSetting>()
        + texts.iter().sum::<usize>()
        + reserved(choices)
        + of_choices.sum::<usize>()
}

/// What a list has reserved for its items, in bytes.
fn reserved<T>(list: &Vec<T>) -> usize {
    list.capacity() * size_of::<T>()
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
    check_abilities(&info.abilities)?;
    count(
        "kinds of channels",
        info.channel_kinds.len(),
        MAX_CHANNEL_KINDS,
    )?;
    count("channels", info.channel_ids.len(), MAX_PLUGIN_CHANNELS)
}

fn check_included(included: &PluginIncluded) -> Result<(), PluginError> {
    check_id(&included.id)?;
    present("the version", &included.version, MAX_PLUGIN_VERSION_LEN)?;
    within("the name", &included.name, MAX_NAME_LEN)?;
    within("the summary", &included.summary, MAX_WORDS_LEN)?;
    within("the publisher", &included.publisher, MAX_NAME_LEN)?;
    check_install(&InstallPlugin {
        size: included.size,
        sha512: included.sha512.clone(),
    })?;
    check_abilities(&included.abilities)
}

fn check_abilities(abilities: &[PluginAbility]) -> Result<(), PluginError> {
    check_capabilities(abilities.iter().map(|one| one.capability.as_str()))?;
    for ability in abilities {
        check_commands(&ability.commands)?;
        let host = ability.network.as_ref().map_or("", |reach| &reach.host);
        within("a place in the network", host, MAX_PLUGIN_CAPABILITY_LEN)?;
    }
    Ok(())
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
