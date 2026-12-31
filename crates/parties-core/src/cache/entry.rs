//! A file of the cache: where it is, and which of two kinds it is.

use super::seal::{FOLDER_LEN, FileName, NAME_LEN, SEAL_OVERHEAD, ServerFolder};
use crate::limits::{DISK_CACHE_MAX_FILE_LEN, DISK_CACHE_MAX_PART_LEN};

/// What the name of a part of a plugin on disk ends with.
const PLUGIN_ENDING: &str = ".plugin";

/// What a file is. Its name on disk says so, because the cache has to know it
/// of the files of a party it has no key for: the two have limits of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    /// A profile picture, or an attachment that is shown in place.
    Picture,
    /// The face, the assets or the code of a plugin.
    Plugin,
}

impl Kind {
    /// The longest content of a file of this kind.
    pub(crate) const fn max_len(self) -> u64 {
        match self {
            Self::Picture => DISK_CACHE_MAX_FILE_LEN,
            Self::Plugin => DISK_CACHE_MAX_PART_LEN,
        }
    }

    /// The longest file of this kind as it is on disk.
    pub(crate) const fn max_sealed_len(self) -> u64 {
        self.max_len() + SEAL_OVERHEAD
    }
}

/// A file of the cache: whose it is, and its name there. What the index
/// counts and the folder holds; neither says which picture or part it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Entry {
    /// The folder of the server the file came from.
    pub server: ServerFolder,
    /// The name of the file in that folder.
    pub name: FileName,
    pub kind: Kind,
}

impl Entry {
    /// What a file is sealed with besides its content: where it is. The kind
    /// is not in it: a file that was given the ending of the other still has to
    /// have the hash it is asked for by.
    pub(super) fn bound(&self) -> [u8; FOLDER_LEN + NAME_LEN] {
        let mut bound = [0; FOLDER_LEN + NAME_LEN];
        bound[..FOLDER_LEN].copy_from_slice(&self.server.0);
        bound[FOLDER_LEN..].copy_from_slice(&self.name.0);
        bound
    }

    /// The name of the file on disk.
    pub(super) fn file_name(&self) -> String {
        let name = self.name.name();
        match self.kind {
            Kind::Picture => name,
            Kind::Plugin => name + PLUGIN_ENDING,
        }
    }

    /// The file a name in the folder of this server is of; none if it is not
    /// one of the cache.
    pub(super) fn named(server: ServerFolder, file_name: &str) -> Option<Self> {
        let (name, kind) = match file_name.strip_suffix(PLUGIN_ENDING) {
            Some(name) => (name, Kind::Plugin),
            None => (file_name, Kind::Picture),
        };
        let name = FileName::from_name(name)?;
        Some(Self { server, name, kind })
    }
}
