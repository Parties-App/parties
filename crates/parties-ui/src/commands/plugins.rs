//! What is asked for on the page "Plugins" of the settings of a party.
//!
//! "Add from a file" begins with a [number](AddNumber) of its own, and what is
//! pressed about that file afterwards says it.
//!
//! What is typed into the settings of a plugin is in no command: it may be a
//! secret, and commands are listed and printed.
//!
//! "Remove" in its dialog is
//! [`Command::AcceptPrompt`](super::Command::AcceptPrompt), and closing a
//! dialog [`Command::CancelPrompt`](super::Command::CancelPrompt), as in every
//! small dialog.

use crate::model::{AddNumber, AdminChannel, PluginApproval, SettingName};

/// A plugin is named by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginCommand {
    /// Ask for the list again, after none came.
    Load,
    /// Show a plugin of the list.
    Select(String),
    /// Turn a plugin on or off.
    Turn { plugin: String, on: bool },
    /// Approve what stands on the page, and turn the plugin on as well.
    Approve {
        approval: PluginApproval,
        turns_on: bool,
    },
    /// Open the dialog that says where a plugin works.
    ChooseChannels(String),
    /// Let the plugin of that dialog work in a channel, or not any more.
    SetChannel { channel: AdminChannel, on: bool },
    /// Turn a setting that is a switch on or off. As every change of a setting
    /// it waits for [`Self::SaveSettings`].
    TurnSetting { setting: SettingName, on: bool },
    /// Open the list of the choices of a setting.
    OpenChoices(SettingName),
    /// Open the dialog that says which roles a setting names.
    ChooseRoles(SettingName),
    /// Put an empty field in the place of a secret that is there.
    ReplaceSecret(SettingName),
    /// The focus left the field of a setting: say what is wrong with it.
    LeaveSetting(SettingName),
    /// Save what is changed in the settings of this plugin.
    SaveSettings(String),
    /// Take back what is changed there.
    ResetSettings(String),
    /// Ask before a plugin is removed.
    AskRemove(String),
    /// Keep the files of the plugin that is to be removed.
    KeepFiles(bool),
    /// Say of each plugin the server turned off with all others that it stays
    /// off.
    LeaveRestOff,
    /// Let everybody use activities.
    AllowEverybody,
    /// "Add from a file": choose one, and read what is in it. Nothing is sent.
    AddFromFile,
    /// Approve what the dialog shows of the file, and send it to the party.
    ApproveFile(AddNumber),
    /// Give up the reading or the sending.
    StopAdding(AddNumber),
    /// "Try again", with the same file.
    AddAgain(AddNumber),
    /// Choose another file in its place.
    ChooseAnotherFile(AddNumber),
}
