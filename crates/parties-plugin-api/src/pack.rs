//! A package out of a folder: for whoever writes a plugin, and for the tests
//! of what reads one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::archive::{Writer, allowed_name};
use crate::limits::{MAX_PACKAGE_FILES, MAX_UNPACKED_LEN};
use crate::package::{Package, PackageError};
use crate::shown::shown;

/// Why a folder makes no package.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// A file or folder could not be read.
    #[error("{} cannot be read: {error}", path.display())]
    Read {
        /// Which.
        path: PathBuf,
        /// What the system says.
        error: io::Error,
    },
    /// It is a link, and what it leads to may be anything.
    #[error("{} is a link; put the file itself there", .0.display())]
    Link(PathBuf),
    /// A package has no place for the name of a file.
    #[error("{} has no place in a package", .0.display())]
    Name(PathBuf),
    /// There are more files than a package can have.
    #[error("the folder has more than {MAX_PACKAGE_FILES} files")]
    TooManyFiles,
    /// The files are larger together than those of any package.
    #[error("the folder has more than {MAX_UNPACKED_LEN} bytes in its files")]
    TooLarge,
    /// The package breaks a rule.
    #[error(transparent)]
    Package(#[from] PackageError),
}

/// Packs everything in `folder` and reads the package as a server does.
///
/// The same files make the same bytes with the same version of this crate.
///
/// # Errors
///
/// A [`PackError`] with the first thing that is wrong.
pub fn pack(folder: &Path) -> Result<(Vec<u8>, Package), PackError> {
    let mut files = Vec::new();
    collect(folder, "", &mut files)?;
    files.sort_unstable();
    let mut writer = Writer::default();
    let mut left = MAX_UNPACKED_LEN as u64;
    for name in &files {
        let path = folder.join(name);
        let unread = |error| PackError::Read {
            path: path.clone(),
            error,
        };
        let len = fs::metadata(&path).map_err(unread)?.len();
        left = left.checked_sub(len).ok_or(PackError::TooLarge)?;
        let contents = fs::read(&path).map_err(unread)?;
        writer.compress(name, &contents).map_err(unread)?;
    }
    let bytes = writer.finish();
    let package = Package::read(&bytes)?;
    Ok((bytes, package))
}

/// The files below `folder`, by their names in the package: `inside` and what
/// follows it, with `/` between.
fn collect(folder: &Path, inside: &str, files: &mut Vec<String>) -> Result<(), PackError> {
    let unread = |error| PackError::Read {
        path: folder.to_owned(),
        error,
    };
    for entry in fs::read_dir(folder).map_err(unread)? {
        let entry = entry.map_err(unread)?;
        let kind = entry.file_type().map_err(unread)?;
        let path = entry.path();
        if kind.is_symlink() {
            return Err(PackError::Link(path));
        }
        let name = match entry.file_name().into_string() {
            Ok(name) => format!("{inside}{name}"),
            Err(_) => return Err(PackError::Name(path)),
        };
        // Also ends the way down: a name has a limit.
        if allowed_name(name.as_bytes()).is_err() {
            return Err(PackError::Name(PathBuf::from(shown(&name))));
        }
        if kind.is_dir() {
            collect(&path, &format!("{name}/"), files)?;
        } else if files.len() == MAX_PACKAGE_FILES {
            return Err(PackError::TooManyFiles);
        } else {
            files.push(name);
        }
    }
    Ok(())
}
