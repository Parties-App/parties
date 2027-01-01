//! What the window asks for to add a plugin from a file, and what comes back.

use std::path::PathBuf;
use std::sync::Arc;

use parties_core::{AddPluginError, PluginFile, PluginFileError, RequestError};

/// One step on the way of a file to the party.
#[derive(Clone, Debug, PartialEq)]
pub enum AddingCall {
    /// Ask the shell for a file.
    Choose,
    /// Read it here. Nothing is sent.
    Read(PathBuf),
    /// Send it, and approve what was shown.
    Send {
        file: Arc<PluginFile>,
        /// Turn it on as well, once it is approved.
        turns_on: bool,
    },
}

/// What became of that, or how far it is.
#[derive(Clone, Debug, PartialEq)]
pub enum AddingDone {
    /// `None`: the user chose nothing.
    Chosen(Option<PathBuf>),
    Read(Result<Arc<PluginFile>, PluginFileError>),
    /// So many percent of the file were sent.
    Sent(u8),
    /// The party has all of it.
    Arrived,
    Added {
        result: Result<(), AddPluginError>,
        /// What came of turning it on, if that was tried.
        turned_on: Option<Result<(), RequestError>>,
    },
}
