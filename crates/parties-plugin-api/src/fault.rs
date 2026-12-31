//! What is wrong with a package or with the value for a setting, in kinds: for
//! the answer of a server, and for the client that reads a file before it sends
//! it. The words of the errors are for whoever makes the plugin.

use parties_proto::v2::{PluginPackageFault, PluginSettingFault};

use crate::ApiVersion;
use crate::archive::ArchiveError;
use crate::manifest::{Fault, ManifestError, ValueError};
use crate::package::PackageError;
use crate::place;

impl PackageError {
    /// It is made for an interface this version does not have.
    pub(crate) fn is_of_another_interface(&self) -> bool {
        let fault = self.fault();
        matches!(
            fault,
            Some(PluginPackageFault::Newer | PluginPackageFault::Older)
        )
    }

    /// The kind of it. `None`: the file could not be read, which says nothing
    /// about what is in it.
    #[must_use]
    pub fn fault(&self) -> Option<PluginPackageFault> {
        Some(match self {
            Self::Read(_) => return None,
            Self::TooLarge { .. } => PluginPackageFault::TooLarge,
            Self::Archive(ArchiveError::NotAnArchive) | Self::Missing(place::MANIFEST) => {
                PluginPackageFault::NoPackage
            }
            Self::Manifest(ManifestError::Key {
                fault: Fault::Api { api },
                ..
            }) => made_for(*api),
            _ => PluginPackageFault::Damaged,
        })
    }
}

impl ValueError {
    /// The kind of it, for whoever shows the setting.
    #[must_use]
    pub const fn fault(&self) -> PluginSettingFault {
        match self {
            Self::TooLong { .. } => PluginSettingFault::TooLong,
            Self::Text(_) | Self::Secret => PluginSettingFault::NotALine,
            Self::NotANumber => PluginSettingFault::NotANumber,
            Self::Range { .. } => PluginSettingFault::OutOfRange,
            Self::Step { .. } => PluginSettingFault::NotAStep,
            Self::NotAToggle | Self::NotAChoice | Self::NotRoles => PluginSettingFault::NotAValue,
            Self::TooManyRoles => PluginSettingFault::TooManyRoles,
        }
    }
}

/// For an interface this version does not have.
fn made_for(api: ApiVersion) -> PluginPackageFault {
    let known = ApiVersion::CURRENT;
    if (api.major, api.minor) > (known.major, known.minor) {
        PluginPackageFault::Newer
    } else {
        PluginPackageFault::Older
    }
}
