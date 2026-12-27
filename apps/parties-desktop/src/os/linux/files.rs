//! The files the client writes for the desktop: where they go, and how, so
//! that nobody ever finds half of one.

use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

/// The longest file that is read, in bytes. Those here have a few hundred,
/// and the lists of the desktop a few thousand.
const MAX_LEN: u64 = 1024 * 1024;

/// What is added to the name of a file while it is written. A desktop reads
/// `*.desktop`, so it passes over what a crash leaves behind.
const UNFINISHED: &str = ".parties-new";

/// The folder of the user that `variable` names, or else `below` in their
/// home. As the XDG Base Directory Specification has it, a relative path in
/// the variable counts for none.
pub(super) fn folder(
    env: impl Fn(&str) -> Option<OsString>,
    variable: &str,
    below: &str,
) -> Option<PathBuf> {
    let absolute = |name: &str| {
        env(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute(variable).or_else(|| Some(absolute("HOME")?.join(below)))
}

/// The text of a file.
///
/// # Errors
///
/// What the system reports; a file that is too long or no text.
pub(super) fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    let read = File::open(path)?
        .take(MAX_LEN + 1)
        .read_to_string(&mut text)?;
    if read as u64 > MAX_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the file is too long",
        ));
    }
    Ok(text)
}

/// Puts `text` in the place of what `path` holds, in one step: until then the
/// old file is there, whole, and it stays there after an error. A link is
/// followed, and the rights of the old file are kept. Folders that are
/// missing are made.
///
/// # Errors
///
/// What the system reports. A link to what is not there is an error too: its
/// file may be on a disk that comes back, so the link is not replaced.
pub(super) fn replace(path: &Path, text: &str) -> io::Result<()> {
    let path = match path.canonicalize() {
        Err(error) if path.is_symlink() => return Err(error),
        followed => followed.unwrap_or_else(|_| path.to_owned()),
    };
    if let Some(folder) = path.parent() {
        // The rights that specification asks for.
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let mut unfinished = path.file_name().unwrap_or(OsStr::new("file")).to_owned();
    unfinished.push(UNFINISHED);
    let unfinished = path.with_file_name(unfinished);
    let written = write(&unfinished, text, &path).and_then(|()| fs::rename(&unfinished, &path));
    if written.is_err() {
        let _ = fs::remove_file(&unfinished);
    }
    written
}

/// Writes a file with the rights of `like`, if that is there, and waits until
/// the disk has it.
fn write(path: &Path, text: &str, like: &Path) -> io::Result<()> {
    let mut file = File::create(path)?;
    if let Ok(old) = fs::metadata(like) {
        file.set_permissions(old.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    #[test]
    fn a_folder_comes_from_its_variable_or_from_the_home() {
        let folder = |variable: Option<&str>, home: Option<&str>| {
            let env = |name: &str| if name == "HOME" { home } else { variable };
            super::folder(|name| env(name).map(OsString::from), "XDG_IT", ".it")
        };
        let own = Some(PathBuf::from("/own"));
        let below = Some(PathBuf::from("/home/one/.it"));
        assert_eq!(folder(Some("/own"), Some("/home/one")), own);
        assert_eq!(folder(Some("/own"), None), own);
        for none in [None, Some(""), Some("relative")] {
            assert_eq!(folder(none, Some("/home/one")), below, "{none:?}");
            assert_eq!(folder(none, None), None, "{none:?}");
            assert_eq!(folder(none, Some("")), None, "{none:?}");
        }
    }

    #[test]
    fn a_file_is_replaced_in_one_step() {
        let temp = tempfile::tempdir().expect("a directory");
        let path = temp.path().join("deep").join("one.desktop");
        replace(&path, "the old text").expect("written");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("set");

        // Whoever has the old one open reads all of it.
        let mut open = File::open(&path).expect("there");
        // A crash left this.
        let unfinished = path.with_file_name("one.desktop.parties-new");
        fs::write(&unfinished, "a longer text that ends in the mid").expect("written");
        replace(&path, "the new one").expect("written");
        let mut old = String::new();
        open.read_to_string(&mut old).expect("read");
        assert_eq!(old, "the old text");
        assert_eq!(read(&path).expect("read"), "the new one");
        let mode = fs::metadata(&path).expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        assert!(!unfinished.exists());

        // A file that cannot be written leaves the old one alone.
        fs::create_dir(&unfinished).expect("made");
        assert!(replace(&path, "never").is_err());
        assert_eq!(read(&path).expect("read"), "the new one");
    }

    #[test]
    fn a_link_stays_one() {
        let temp = tempfile::tempdir().expect("a directory");
        let (file, link) = (temp.path().join("kept"), temp.path().join("link"));
        fs::write(&file, "old").expect("written");
        symlink(&file, &link).expect("linked");
        replace(&link, "new").expect("written");
        assert!(link.is_symlink());
        assert_eq!(read(&file).expect("read"), "new");
    }

    #[test]
    fn a_link_to_what_is_not_there_is_left_alone() {
        let temp = tempfile::tempdir().expect("a directory");
        let link = temp.path().join("link");
        let away = temp.path().join("away").join("kept");
        symlink(&away, &link).expect("linked");
        let error = replace(&link, "new").expect_err("refused");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(fs::read_link(&link).expect("still a link"), away);
        assert_eq!(fs::read_dir(temp.path()).expect("read").count(), 1);
    }

    #[test]
    fn what_is_too_long_or_no_text_is_not_read() {
        let temp = tempfile::tempdir().expect("a directory");
        let path = temp.path().join("file");
        let longest = "x".repeat(MAX_LEN as usize);
        fs::write(&path, &longest).expect("written");
        assert_eq!(read(&path).expect("read").len(), longest.len());
        for bad in [(longest + "x").into_bytes(), vec![b'a', 0xff]] {
            fs::write(&path, bad).expect("written");
            let error = read(&path).expect_err("refused");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
    }
}
