//! What the window asks of the plugins of a party, and what comes back.

use parties_core::{PluginList, RequestError};
use parties_proto::v2;

use crate::live::source::SessionKey;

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
    List(ListFor),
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
}

/// Who waits for a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListFor {
    /// The number of the page.
    pub page: u32,
    /// How many answers to changes the page had heard when it asked. A list
    /// that comes after one more is from before that change.
    pub heard: u64,
}

/// What a call about plugins led to.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginAnswer {
    pub session: SessionKey,
    pub done: PluginDone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PluginDone {
    Listed(ListFor, Result<PluginList, RequestError>),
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
}
