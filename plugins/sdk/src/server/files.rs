//! What a plugin keeps in its folder: one value to a file, which is written
//! whole or not at all.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use parties_proto::plugins::is_device;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::hash::fnv;
use crate::message::{Bounds, NotAMessage, SendError, read_within, write};

/// The most bytes of a value that is kept, 16 MiB.
pub const MAX_FILE_LEN: usize = 16 * 1024 * 1024;

/// The most letters of the name of a value.
pub const MAX_FILE_NAME_LEN: usize = 100;

/// A file is the plugin's own word: it may hold more than a message does.
const OF_A_FILE: Bounds = Bounds {
    depth: crate::message::MAX_DEPTH,
    things: MAX_FILE_LEN,
};

/// How every file begins: what it is, and the version of this form.
const MAGIC: [u8; 8] = *b"pplugin\x01";
/// The magic and the sum of what comes behind it.
const HEAD: usize = MAGIC.len() + size_of::<u64>();

/// Why a value was not kept, or not read.
#[derive(Debug)]
pub enum FileError {
    /// No value can have this name ([`Party::save`](super::Party::save)).
    Name(String),
    /// The file cannot be written or read.
    Io(PathBuf, io::Error),
    /// It is not as it was written: cut off, changed, or of something else.
    Damaged(PathBuf),
    /// It is as it was written, and no value of this type: an earlier version
    /// of the plugin kept another one there.
    AnotherType(PathBuf, NotAMessage),
    /// The value has more bytes than [`MAX_FILE_LEN`], or cannot be written at all.
    Unwritable(SendError),
    /// The value could be written and not read back, so it was not kept.
    Unreadable(NotAMessage),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(name) => write!(
                formatter,
                "nothing can be kept under the name {name:?}: one has 1 to {MAX_FILE_NAME_LEN} \
                 letters from a to z, digits, `-`, `_` and `.`, without a dot at either end and \
                 without `{BESIDE}` at the end, and is no device of Windows (con, nul, com1)"
            ),
            Self::Io(path, error) => write!(formatter, "{}: {error}", path.display()),
            Self::Damaged(path) => write!(formatter, "{} is damaged", path.display()),
            Self::AnotherType(path, error) => {
                write!(
                    formatter,
                    "{} holds something else: {error}",
                    path.display()
                )
            }
            Self::Unwritable(error) => write!(formatter, "the value cannot be kept: {error}"),
            Self::Unreadable(error) => {
                write!(formatter, "the value could not be read back: {error}")
            }
        }
    }
}

impl std::error::Error for FileError {}

/// Where the value of this name lies: directly in the folder, on every system.
/// A name with a path in it would lead out of it, and one that only some
/// systems have is a fault that nobody sees on the computer of the author.
pub(super) fn place_of(folder: &Path, name: &str) -> Result<PathBuf, FileError> {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
    let is_one = (1..=MAX_FILE_NAME_LEN).contains(&name.len())
        && name.bytes().all(letter)
        && !name.starts_with('.')
        && !name.ends_with('.')
        // The next value of another one. Windows takes large letters for small.
        && !name.to_ascii_lowercase().ends_with(BESIDE)
        && !is_device(name);
    if is_one {
        Ok(folder.join(name))
    } else {
        Err(FileError::Name(name.to_owned()))
    }
}

/// Writes the value beside the file and then puts it in its place, so that the
/// file is at any time the old one or the new one.
///
/// A value that could not be read back is not put there. One that lies too deep
/// in itself is such a value, and so is one whose serde leaves things out.
pub(super) fn save<T: Serialize + DeserializeOwned>(
    path: &Path,
    value: &T,
) -> Result<(), FileError> {
    let value = write(value, MAX_FILE_LEN).map_err(FileError::Unwritable)?;
    read_within::<T>(&value, OF_A_FILE).map_err(FileError::Unreadable)?;
    let beside = beside(path);
    let put = fill(&beside, &value).and_then(|()| fs::rename(&beside, path));
    put.map_err(|error| {
        // What was begun takes room of the folder. It may not be there.
        let _ = fs::remove_file(&beside);
        FileError::Io(path.to_owned(), error)
    })
}

/// Writes the file, and has closed it when it is done.
fn fill(path: &Path, value: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(&MAGIC)?;
    file.write_all(&fnv(value).to_le_bytes())?;
    file.write_all(value)?;
    // On the disk before its name is, or a computer that loses its power has
    // the name without the value.
    file.sync_all()
}

/// Stands behind the name of a value while the next one is written.
const BESIDE: &str = ".new";

/// The place of the next value, until it is whole.
fn beside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(BESIDE);
    PathBuf::from(name)
}

/// Reads the value back. None when there is no such file.
pub(super) fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, FileError> {
    let failed = |error| FileError::Io(path.to_owned(), error);
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    let damaged = || FileError::Damaged(path.to_owned());
    let mut data = Vec::new();
    // One byte more than there can be, so that a longer file shows.
    let most = (HEAD + MAX_FILE_LEN + 1) as u64;
    file.take(most).read_to_end(&mut data).map_err(failed)?;
    let value = data.strip_prefix(&MAGIC).ok_or_else(damaged)?;
    let (sum, value) = value.split_first_chunk().ok_or_else(damaged)?;
    if value.len() > MAX_FILE_LEN || fnv(value) != u64::from_le_bytes(*sum) {
        return Err(damaged());
    }
    let value = read_within(value, OF_A_FILE);
    value
        .map(Some)
        .map_err(|error| FileError::AnotherType(path.to_owned(), error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::party::Folder;

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).expect("the folder");
        let name = |entry: io::Result<fs::DirEntry>| entry.expect("an entry").file_name();
        let names = entries.map(|entry| name(entry).into_string().expect("a name"));
        names.collect()
    }

    #[test]
    fn a_name_is_that_of_a_file_in_the_folder_on_every_system() {
        let folder = Path::new("folder");
        let longest = "x".repeat(MAX_FILE_NAME_LEN);
        for name in ["rung", "table-17", "a_b.c", "News", "console", &longest] {
            let place = place_of(folder, name).expect("a name");
            assert_eq!(place, folder.join(name));
        }
        let long = "x".repeat(MAX_FILE_NAME_LEN + 1);
        let wrong = [
            "", ".", "..", "../x", "a/b", "/a", "a\\b", "c:", "a:b", ".a", "a.", "a ", "a\n", "ж",
            "con", "NUL.txt", "com1", "a.new", "a.NEW", "a.New", ".new", &long,
        ];
        for name in wrong {
            let refused = place_of(folder, name);
            assert!(
                matches!(&refused, Err(FileError::Name(one)) if one == name),
                "{name}"
            );
            let said = refused.expect_err("it is refused").to_string();
            assert!(said.contains("without `.new` at the end"), "{said}");
        }
    }

    #[test]
    fn what_is_kept_is_read_back_and_replaced() {
        let folder = Folder::new();
        let path = folder.path().join("chips");
        assert_eq!(load::<u64>(&path).expect("no fault"), None);
        for chips in [5_u64, 2, 1 << 40] {
            save(&path, &chips).expect("kept");
            assert_eq!(load(&path).expect("read"), Some(chips));
        }
        assert_eq!(names(folder.path()), ["chips"], "nothing is left beside it");
    }

    #[test]
    fn a_value_that_cannot_be_written_leaves_the_old_one() {
        let folder = Folder::new();
        let path = folder.path().join("kept");
        save(&path, &"old".to_owned()).expect("kept");
        let long = "x".repeat(MAX_FILE_LEN);
        let refused = save(&path, &long);
        assert!(matches!(refused, Err(FileError::Unwritable(_))));
        // The place beside it is taken: the disk refuses.
        fs::create_dir(beside(&path)).expect("a folder");
        assert!(matches!(
            save(&path, &"new".to_owned()),
            Err(FileError::Io(..))
        ));
        assert_eq!(load(&path).expect("read"), Some("old".to_owned()));
    }

    /// It is known when it is kept, and not when the next run wants it.
    #[test]
    fn what_could_not_be_read_back_is_not_kept() {
        #[derive(Serialize, serde::Deserialize)]
        struct Nested(Vec<Nested>);

        #[derive(Serialize, serde::Deserialize)]
        struct Left {
            #[serde(skip_serializing_if = "Option::is_none")]
            first: Option<u8>,
            second: u64,
        }

        let folder = Folder::new();
        let path = folder.path().join("kept");
        save(&path, &7_u8).expect("kept");
        let nested = (0..100).fold(Nested(Vec::new()), |inside, _| Nested(vec![inside]));
        let refused = save(&path, &nested);
        assert!(matches!(
            refused,
            Err(FileError::Unreadable(NotAMessage::TooDeep))
        ));
        let left = Left {
            first: None,
            second: 300,
        };
        assert!(matches!(save(&path, &left), Err(FileError::Unreadable(_))));
        assert_eq!(load(&path).expect("read"), Some(7_u8));
    }

    /// What a server leaves that ended in the middle of writing.
    #[test]
    fn what_was_half_written_does_not_count_and_goes_with_the_next() {
        let folder = Folder::new();
        let path = folder.path().join("kept");
        save(&path, &7_u8).expect("kept");
        fs::write(beside(&path), b"half").expect("written");
        assert_eq!(load(&path).expect("read"), Some(7_u8));
        save(&path, &8_u8).expect("kept");
        assert_eq!(load(&path).expect("read"), Some(8_u8));
        assert_eq!(names(folder.path()), ["kept"]);
    }

    #[test]
    fn a_damaged_file_is_an_error_wherever_it_is_damaged() {
        let folder = Folder::new();
        let path = folder.path().join("kept");
        save(&path, &(1_u64, "two".to_owned())).expect("kept");
        let whole = fs::read(&path).expect("read");
        let is_damaged = |data: &[u8]| {
            fs::write(&path, data).expect("written");
            matches!(load::<(u64, String)>(&path), Err(FileError::Damaged(_)))
        };
        for at in 0..whole.len() {
            assert!(is_damaged(&whole[..at]), "cut off at {at}");
            let mut other = whole.clone();
            other[at] ^= 1;
            assert!(is_damaged(&other), "changed at {at}");
        }
        assert!(is_damaged(&[&whole[..], b"x"].concat()), "longer");
    }

    #[test]
    fn a_value_of_another_type_is_told_from_a_damaged_one() {
        let folder = Folder::new();
        let path = folder.path().join("kept");
        save(&path, &"a name".to_owned()).expect("kept");
        let other = load::<[u64; 9]>(&path);
        assert!(matches!(other, Err(FileError::AnotherType(..))));
    }
}
