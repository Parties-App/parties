//! What the Storage page edits.

use super::access::{Access, Group};
use super::{PICTURE_CACHE_RANGE_MIB, defaults};

/// What the Storage page edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageSettings {
    /// The most the pictures kept on disk may take (the profile pictures
    /// of others and the images of chats), in mebibytes
    /// ([`PICTURE_CACHE_RANGE_MIB`]). What was used longest ago goes
    /// first.
    pub picture_cache_mib: u32,
}

impl Default for StorageSettings {
    fn default() -> Self {
        Self {
            picture_cache_mib: defaults::PICTURE_CACHE_MIB,
        }
    }
}

impl Group for StorageSettings {
    const PREFIX: &'static str = "storage";

    fn fields(&mut self, access: &mut Access<'_>) {
        access.int(
            "picture_cache_mib",
            &mut self.picture_cache_mib,
            PICTURE_CACHE_RANGE_MIB,
        );
    }
}
