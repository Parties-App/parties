//! The names of files: every one can stand in a folder of every system, and
//! all of them beside each other.

use std::collections::HashMap;
use std::collections::hash_map::Entry as Place;

use parties_proto::plugins::is_device;

use super::{ArchiveError, Entry};
use crate::limits::MAX_NAME_LEN;
use crate::shown::shown;

/// The name of a file: a path inside, in letters every system has. That
/// leaves out `../`, a path from the root, a drive, `\` and a folder, whose
/// name ends with `/`; and what Windows reads as another name: a dot at the
/// end of a step, and its devices.
pub(crate) fn allowed_name(name: &[u8]) -> Result<&str, ArchiveError> {
    let refused = || ArchiveError::Name(shown(&String::from_utf8_lossy(name)));
    let text = core::str::from_utf8(name).map_err(|_| refused())?;
    if text.len() <= MAX_NAME_LEN && text.split('/').all(is_step) {
        Ok(text)
    } else {
        Err(refused())
    }
}

/// Whether a file or a folder can have this name.
fn is_step(step: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.');
    !step.is_empty()
        && step.bytes().all(letter)
        && !step.starts_with('.')
        && !step.ends_with('.')
        && !is_device(step)
}

/// Whether all files can lie in one folder: none has the name of another, no
/// two names or folders differ only in the case of their letters, and none is
/// a folder for another.
pub(super) fn different_names(entries: &[Entry<'_>]) -> Result<(), ArchiveError> {
    // Every path, of a file and of the folders around it, in small letters:
    // how it is written and whether it is a file.
    let mut seen: HashMap<String, (&str, bool)> = HashMap::with_capacity(entries.len());
    for entry in entries {
        let folders = entry.name.match_indices('/').map(|(at, _)| (at, false));
        for (end, is_file) in folders.chain([(entry.name.len(), true)]) {
            let path = &entry.name[..end];
            let (other, other_is_file) = match seen.entry(path.to_ascii_lowercase()) {
                Place::Vacant(place) => {
                    place.insert((path, is_file));
                    continue;
                }
                Place::Occupied(place) => *place.get(),
            };
            if other != path {
                return Err(ArchiveError::OnlyCase(other.to_owned(), path.to_owned()));
            }
            match (is_file, other_is_file) {
                (false, false) => {}
                (true, true) => return Err(ArchiveError::Twice(path.to_owned())),
                _ => return Err(ArchiveError::FileAndFolder(path.to_owned())),
            }
        }
    }
    Ok(())
}
