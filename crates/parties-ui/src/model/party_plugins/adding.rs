//! A plugin on its way from a file to the party: what stands over the page,
//! the question before it is sent, and what is said when it did not work.

use super::{PluginAbility, Press};
use crate::msg;

/// Which of the files that were chosen: no two have the same number, so that
/// a press means the one it was made for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct AddNumber(pub u64);

/// A file that is read, or a plugin that is sent, over both cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginOnItsWay {
    pub number: AddNumber,
    /// What the plugin is called, or its file while that is read.
    pub name: String,
    pub step: PluginStep,
}

/// How far it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginStep {
    /// The file is read on this computer.
    Reading,
    /// So many percent of it were sent.
    Sending(u8),
    /// The party has all of it.
    Checking,
}

impl PluginStep {
    /// "Sending, 40%".
    pub fn text(self) -> String {
        match self {
            Self::Sending(percent) => msg::plugins_sending(&msg::common_percent(percent)),
            Self::Reading | Self::Checking => self.begins().to_owned(),
        }
    }

    /// What is announced as it begins: "Sending".
    pub fn begins(self) -> &'static str {
        match self {
            Self::Reading => msg::plugins_reading(),
            Self::Sending(_) => msg::plugins_sending_begins(),
            Self::Checking => msg::plugins_checking_file(),
        }
    }

    /// How far its line is filled, in percent. None while the file is read.
    pub const fn line(self) -> Option<u8> {
        match self {
            Self::Reading => None,
            Self::Sending(percent) => Some(percent),
            Self::Checking => Some(100),
        }
    }

    /// Whether it can be stopped: not when the party may have all of it.
    pub const fn stops(self) -> bool {
        !matches!(self, Self::Checking)
    }
}

/// "Add Poker?"
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginOffered {
    pub number: AddNumber,
    pub name: String,
    /// The owner approved a version of it before.
    pub is_update: bool,
    /// Its version, and who stands in the file as its maker.
    pub about: String,
    pub abilities: Vec<PluginAbility>,
    /// It can be approved: this version knows all it asks for.
    pub approves: bool,
}

/// "This file cannot be added"
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginNotAdded {
    pub number: AddNumber,
    pub title: String,
    pub text: String,
    pub next: AddNext,
}

/// What there is to do about a plugin that was not added, besides closing the
/// dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddNext {
    Nothing,
    /// "Try again", with the same file.
    Again(Press),
    /// "Choose another file".
    AnotherFile,
}
