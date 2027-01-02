//! Adding a plugin that comes with the server: nothing is read on this device
//! and nothing is sent but the request.

use parties_proto::v2::{self, PluginConflict};

use super::super::SessionHandle;
use super::adding::{in_turn, is_said_to_wait};
use crate::error::RequestError;
use crate::plugins::{AddPluginError, PluginFile};
use crate::transfer::TransferError;

impl SessionHandle {
    /// Has the server put the package in its place. The server compares what it
    /// has of the plugin with what the person was shown, so that no package is
    /// replaced they know nothing of.
    pub(super) async fn install_included(&self, file: &PluginFile) -> Result<(), AddPluginError> {
        if self.has_arrived(file).await? {
            return Ok(());
        }
        let installed = file.installed.as_ref();
        let request = v2::InstallIncludedPlugin {
            plugin_id: file.id.clone(),
            sha512: file.sha512.to_vec().into(),
            installed_sha512: installed
                .map_or_else(Vec::new, |one| one.sha512.clone())
                .into(),
        };
        let error = match in_turn(|| self.request(request.clone()), is_said_to_wait).await {
            Ok(()) => return Ok(()),
            Err(error) => not_installed(error),
        };
        // It may be this very package that came meanwhile: asked for before, by
        // a call whose answer was lost.
        if error == AddPluginError::PartyChanged && self.has_arrived(file).await? {
            return Ok(());
        }
        Err(error)
    }
}

fn not_installed(error: RequestError) -> AddPluginError {
    match error {
        RequestError::PluginConflict { conflict, .. } => match conflict {
            PluginConflict::PackageChanged => AddPluginError::FileChanged,
            PluginConflict::PartyChanged => AddPluginError::PartyChanged,
            PluginConflict::StillRemoving => AddPluginError::StillRemoving,
            PluginConflict::AnotherOnItsWay => AddPluginError::AnotherOnItsWay,
            PluginConflict::Unspecified => unknown(error),
        },
        // Every server that knows the request says what is in the way. This one
        // is newer, and what it says has no word here: nobody is told another.
        RequestError::Conflict { .. } => unknown(error),
        // The server does not come with it any more.
        RequestError::NotFound { .. } => AddPluginError::FileChanged,
        // It may be installed for all that.
        RequestError::TimedOut => TransferError::TimedOut.into(),
        other => super::refused(other).into(),
    }
}

const fn unknown(error: RequestError) -> AddPluginError {
    AddPluginError::Failed(TransferError::Refused(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever adds one hears the same words as for a file they send.
    #[test]
    fn every_refusal_has_its_error() {
        let message = String::new;
        let conflict = |conflict| RequestError::PluginConflict {
            conflict,
            message: message(),
        };
        let not_found = RequestError::NotFound { message: message() };
        let internal = || RequestError::Internal { message: message() };
        let unknown = || RequestError::Conflict { message: message() };
        let refused = |error| AddPluginError::Failed(TransferError::Refused(error));
        for (error, expected) in [
            (
                conflict(PluginConflict::AnotherOnItsWay),
                AddPluginError::AnotherOnItsWay,
            ),
            (
                conflict(PluginConflict::PackageChanged),
                AddPluginError::FileChanged,
            ),
            (
                conflict(PluginConflict::PartyChanged),
                AddPluginError::PartyChanged,
            ),
            (
                conflict(PluginConflict::StillRemoving),
                AddPluginError::StillRemoving,
            ),
            (not_found, AddPluginError::FileChanged),
            (
                RequestError::LimitExceeded { message: message() },
                AddPluginError::Full,
            ),
            (RequestError::Disconnected, AddPluginError::Disconnected),
            (RequestError::NotConnected, AddPluginError::Disconnected),
            (
                RequestError::TimedOut,
                AddPluginError::Failed(TransferError::TimedOut),
            ),
            (internal(), refused(internal())),
            (unknown(), refused(unknown())),
            (
                conflict(PluginConflict::Unspecified),
                refused(conflict(PluginConflict::Unspecified)),
            ),
        ] {
            assert_eq!(not_installed(error), expected);
        }
    }
}
