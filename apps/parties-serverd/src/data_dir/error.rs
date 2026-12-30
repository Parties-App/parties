//! What can go wrong with the data directory.

use std::io;
use std::path::{Path, PathBuf};

use parties_server::StorageError;
use thiserror::Error;

/// What went wrong with the data directory.
#[derive(Debug, Error)]
pub enum DataError {
    /// A file or directory could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// Which.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// Another process uses the data directory: a server, or an offline
    /// command.
    #[error("{0}: another parties-server process uses this data directory")]
    InUse(PathBuf),
    /// The data directory has no database yet: it is a new server, and only
    /// a start makes one.
    #[error("{0}: there is no database here")]
    NoDatabase(PathBuf),
    /// A file that must be readable by the server's account only could not
    /// be restricted to it, and was not written.
    #[error(
        "{path}: cannot be restricted to the account the server runs as ({problem}); it was not written"
    )]
    NotPrivate {
        /// Which.
        path: PathBuf,
        /// What the system said.
        problem: String,
    },
    /// The database could not be opened, backed up or migrated, or does not
    /// hold the server's identity key.
    #[error("{path}: {source}")]
    Database {
        /// The database file.
        path: PathBuf,
        /// Why.
        source: StorageError,
    },
}

pub(super) fn io_error(path: &Path) -> impl FnOnce(io::Error) -> DataError + '_ {
    move |source| DataError::Io {
        path: path.to_path_buf(),
        source,
    }
}
