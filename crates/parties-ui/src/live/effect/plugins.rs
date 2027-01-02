//! What the window asks of the plugins of a party, and what comes back.

use parties_core::{PluginList, RequestError};
use parties_proto::v2;

use super::Outcome;
use crate::live::source::SessionKey;
use crate::live::view::StartNumber;
use crate::model::AddNumber;

mod adding;

pub use self::adding::{AddingCall, AddingDone};

/// A call about the plugins of the party of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginAsk {
    pub session: SessionKey,
    pub call: PluginCall,
}

/// A plugin as a call names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedPlugin {
    pub id: String,
    /// What it is called in the notice of a call that failed.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginCall {
    List(ListNumber),
    Turn {
        plugin: NamedPlugin,
        on: bool,
    },
    /// Turn off one after the other, up to the first that fails.
    TurnOff(Vec<NamedPlugin>),
    Approve {
        plugin: NamedPlugin,
        approval: v2::ApprovePlugin,
        /// Turn it on as well, once it is approved.
        turns_on: bool,
    },
    /// Let it work in these channels, of those the user sees.
    SetChannels {
        plugin: NamedPlugin,
        channels: Vec<u64>,
    },
    Remove {
        plugin: NamedPlugin,
        keep_files: bool,
    },
    /// Save these of its settings, all or none.
    Configure {
        plugin: NamedPlugin,
        save: SaveNumber,
        changes: Vec<v2::PluginSettingChange>,
    },
    /// A step of a plugin that is added from a file, which may take minutes.
    Adding(AddNumber, AddingCall),
    StartActivity(ActivityStartAsk),
    EndActivity(ActivityEnd),
}

/// The start of an activity of a plugin in a voice channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityStartAsk {
    pub number: StartNumber,
    pub party: u64,
    pub room: u64,
    pub plugin: String,
    /// What it is called in the notice of a start that failed.
    pub name: String,
}

/// The end of an activity for everybody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityEnd {
    pub activity: u64,
    /// What it is called in the notice of an end that failed.
    pub name: String,
}

/// Which of the lists the window asked for: no two have the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListNumber(pub u64);

/// Which of the saves of settings: no two have the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveNumber(pub u64);

/// What a call about plugins led to.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginAnswer {
    pub session: SessionKey,
    pub done: PluginDone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginDone {
    Listed(ListNumber, Result<PluginList, RequestError>),
    Turned {
        plugin: NamedPlugin,
        on: bool,
        result: Result<(), RequestError>,
    },
    TurnedOff {
        /// Those that were asked for.
        asked: Vec<NamedPlugin>,
        /// The place of the one that failed, and why. Those behind it were
        /// left as they are.
        failed: Option<(usize, RequestError)>,
    },
    Approved {
        plugin: NamedPlugin,
        result: Result<(), RequestError>,
        /// What came of turning it on, if that was tried.
        turned_on: Option<Result<(), RequestError>>,
    },
    ChannelsSet {
        plugin: NamedPlugin,
        channels: Vec<u64>,
        result: Result<(), RequestError>,
    },
    Removed {
        plugin: NamedPlugin,
        result: Result<(), RequestError>,
    },
    Configured {
        plugin: NamedPlugin,
        save: SaveNumber,
        result: Result<(), RequestError>,
    },
    Adding(AddNumber, AddingDone),
    ActivityStarted(ActivityStartAsk, Result<(), RequestError>),
    ActivityEnded(ActivityEnd, Result<(), RequestError>),
}

impl Outcome {
    /// Whether it is the answer to the start of an activity. The party told of
    /// the activity before.
    pub fn is_of_a_start(&self) -> bool {
        matches!(self, Self::Plugins(answer) if matches!(answer.done, PluginDone::ActivityStarted(..)))
    }
}
