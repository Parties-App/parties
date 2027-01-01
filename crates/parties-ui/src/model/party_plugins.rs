//! The page "Plugins" of the settings of a party: what stands on it, in the
//! words it is shown in.
//!
//! Names, summaries and notices are texts of a plugin or of its maker: shown
//! as they are, never interpreted.

use super::{AdminChannel, Picture};
use crate::msg;

mod adding;
mod settings;

pub use self::adding::{
    AddNext, AddNumber, PluginNotAdded, PluginOffered, PluginOnItsWay, PluginStep,
};
pub use self::settings::{
    PluginSettings, SettingChange, SettingFocus, SettingName, SettingRefused, SettingRow,
    SettingText, SettingsUnsaved, bounds, setting_change,
};

/// The page, as long as it is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartyPlugins {
    pub state: PluginsState,
    /// The plugins, in the order of the party.
    pub rows: Vec<PluginRow>,
    /// The one the detail is about. `None` while there is none.
    pub chosen: Option<PluginDetail>,
    /// The user owns the party: only they add, approve and remove.
    pub is_owner: bool,
    /// "Add from a file", for the owner.
    pub adds: Press,
    /// A plugin that is read or sent from here.
    pub on_its_way: Option<PluginOnItsWay>,
    /// "The server turned all plugins off", with its button.
    pub all_off: PluginsOffer,
    /// "No role has the permission for activities", with its button.
    pub nobody_may: PluginsOffer,
}

impl PartyPlugins {
    /// The settings of the plugin on show, if there is something to set.
    pub fn settings(&self) -> Option<&PluginSettings> {
        self.chosen.as_ref()?.settings.as_ref()
    }

    /// What stands in the list while the party has no plugin.
    pub fn none_text(&self) -> &'static str {
        if self.is_owner {
            msg::plugins_none()
        } else {
            msg::plugins_none_other()
        }
    }
}

/// Whether there is a list to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PluginsState {
    #[default]
    Loading,
    /// None ever came. A list that is there stays when a later one does not
    /// come.
    Failed,
    Ready,
}

/// A notice over both cards, and what its button is to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PluginsOffer {
    /// There is nothing to say.
    #[default]
    None,
    /// It is said, and somebody else has to do something about it.
    Said,
    Offered,
    /// The button was pressed, and the party has not answered yet.
    UnderWay,
}

/// The colour of what is said of a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginTone {
    Muted,
    Warning,
    Danger,
}

/// A plugin in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginRow {
    pub id: String,
    /// Its name, or its id while the server has not read it.
    pub name: String,
    pub icon: Option<Picture>,
    /// How it stands: "Off until you approve it".
    pub stands: String,
    pub tone: PluginTone,
}

/// The plugin that was chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginDetail {
    pub id: String,
    pub name: String,
    pub icon: Option<Picture>,
    /// What it is, in its own words. Empty when it says nothing.
    pub summary: String,
    /// "Version 1.2.0, made by Night Shift." Empty when nothing is known.
    pub version: String,
    pub head: PluginHead,
    /// What is to be said of it: of its state first, then its own word.
    pub notices: Vec<PluginNotice>,
    /// What it may do; `None` while the server has not read it.
    pub abilities: Option<Vec<PluginAbility>>,
    /// What can be set of it, with what is typed there. `None` when there is
    /// nothing to set, or the server has not read it.
    pub settings: Option<PluginSettings>,
    /// Where it works: "Lounge, Late night and Quiet focus".
    pub channels: String,
    /// The channels can be chosen now.
    pub channels_open: bool,
    /// "31 MB of memory now, and 48 MB of files."
    pub uses: String,
    /// Whether it can be removed now; `None` for who does not remove.
    pub removes: Option<bool>,
}

/// What stands at the right of the head of the detail.
#[derive(Clone, Debug, PartialEq)]
pub enum PluginHead {
    Switch {
        /// Where the switch stands: what is wanted, or was just pressed.
        on: bool,
        press: Press,
    },
    /// "Approve", or "Approve and turn on".
    Approve {
        /// Exactly what stands on the page.
        approval: PluginApproval,
        turns_on: bool,
        press: Press,
    },
    /// It waits for the owner.
    Nothing,
}

/// What a press on a control does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Press {
    #[default]
    Acts,
    /// Nothing: what it began is not over.
    Waits,
    /// Nothing, as the plugin stands.
    Rests,
}

/// What the owner approves, as it was shown to them. The party refuses it when
/// it has something else by then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginApproval {
    pub plugin: String,
    pub version: String,
    pub capabilities: Vec<String>,
    pub sha512: Vec<u8>,
}

/// One thing that is said of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginNotice {
    pub look: NoticeLook,
    /// Empty for a bare line.
    pub title: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeLook {
    /// A sentence without a block and without a title.
    Line,
    Neutral,
    Warning,
    Danger,
}

/// One thing a plugin may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAbility {
    pub sign: AbilitySign,
    pub what: String,
    /// What that means.
    pub means: String,
    /// An update asks for it, and the version before did not.
    pub is_new: bool,
}

/// Which icon an ability has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilitySign {
    Internet,
    Play,
    Commands,
    Write,
    Read,
    Hear,
    Files,
    Unknown,
}

/// The dialog about the plugin that was chosen, or about one from a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginDialog {
    Channels(PluginChannels),
    Remove(PluginRemoval),
    /// The question before a plugin is sent to the party.
    Add(PluginOffered),
    NotAdded(PluginNotAdded),
}

impl PluginDialog {
    pub fn title(&self) -> String {
        match self {
            Self::Channels(channels) => msg::plugins_channels_title(&channels.name),
            Self::Remove(removal) => msg::plugins_remove_title(&removal.name),
            Self::Add(offered) if offered.is_update => msg::plugins_update_title(&offered.name),
            Self::Add(offered) => msg::plugins_add_title(&offered.name),
            Self::NotAdded(failed) => failed.title.clone(),
        }
    }
}

/// "Where a plugin works": each switch takes effect at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginChannels {
    pub plugin: String,
    pub name: String,
    pub channels: Vec<PluginChannel>,
    /// It works in channels the user does not see.
    pub elsewhere: bool,
}

/// A channel a plugin can work in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginChannel {
    pub channel: AdminChannel,
    pub name: String,
    pub on: bool,
}

/// "Remove Music?"
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRemoval {
    pub plugin: String,
    pub name: String,
    /// How large its files are; `None` while nobody has counted them.
    pub files: Option<String>,
    pub keep_files: bool,
    /// The party was asked, and has not answered yet.
    pub removing: bool,
}
