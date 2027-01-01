//! What the core asks a shell about files.

use std::path::PathBuf;
use std::sync::Arc;

use crate::msg;

/// What the core asks the shell's file dialogs for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// Files to attach to the message being written. It takes `room` more;
    /// the core leaves out what is beyond that, and says so. A shell to which
    /// each file is work may leave them out itself, and says it then
    /// ([`files_left_out`]).
    Attach { room: usize },
    /// One picture, to become the user's profile picture.
    Picture,
    /// A photo that the user takes now with the camera of the device, for the
    /// same. Only a shell that said so is asked
    /// ([`LiveOptions::takes_photos`](super::LiveOptions::takes_photos)). The
    /// file was made for this question alone: the core reads it and deletes it.
    Photo,
    /// The file of a plugin, to add it to a party.
    Plugin,
    /// Where to save a file of a message.
    Save {
        /// The name the file has in the party: text of another member, a
        /// suggestion for the dialog to show and nothing to build a path
        /// from.
        name: String,
        /// The user tries again what failed: the path the shell gave the
        /// first time. What had arrived is kept beside it, and the download
        /// goes on from there if it gets the same path.
        earlier: Option<PathBuf>,
    },
}

/// Why there is no photo, though the user wanted one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPhoto {
    /// Parties may not use the camera, and the system asks the user no more. A
    /// user who has just said no has chosen nothing.
    NotAllowed,
    /// Nothing opened that could take one.
    NotOpened,
}

/// Asks the user for files, as a file dialog does, and returns the paths
/// they chose: none when they chose nothing. It is called on a thread that
/// may block for as long as the dialog is open.
///
/// A shell that has to get the chosen files first, which may take minutes on
/// a phone, calls the second argument once the user has chosen, and not when
/// they are asked. For files of a message the window then says that they are
/// on their way ([`FilesComing`](crate::model::FilesComing)), until this
/// returns; for anything else the call does nothing.
///
/// Only [`FileRequest::Photo`] fails: a dialog that did not open is a choice of
/// nothing.
pub type ChooseFiles =
    Arc<dyn Fn(&FileRequest, &dyn Fn()) -> Result<Vec<PathBuf>, NoPhoto> + Send + Sync>;

/// What the user is told when they chose more files than the message takes:
/// only the first `taken` were.
#[must_use]
pub fn files_left_out(taken: usize) -> String {
    msg::files_left_out(taken)
}
