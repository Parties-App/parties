//! What a path of a plugin must be before it is followed.

use wasmtime_wasi::p2::FsResult;
use wasmtime_wasi::p2::bindings::filesystem::types::ErrorCode;

use crate::limits::MAX_PATH_LEN;

/// Every part of a path costs calls of the system, all of them within one call
/// of the plugin, which nothing interrupts. So there is a bound on it.
///
/// # Errors
///
/// [`ErrorCode::NameTooLong`] when it is longer, and [`ErrorCode::Invalid`]
/// when Windows would understand something else by it.
pub(super) fn check(path: &str) -> FsResult<()> {
    if path.len() > MAX_PATH_LEN {
        return Err(ErrorCode::NameTooLong.into());
    }
    if cfg!(windows) && !path.split(['/', '\\']).all(is_plain) {
        return Err(ErrorCode::Invalid.into());
    }
    Ok(())
}

/// Whether only a folder can have this path: it ends between two names, or in
/// no name.
pub(super) fn is_of_folder(path: &str) -> bool {
    let name = path.rsplit(is_between).next().unwrap_or_default();
    !path.is_empty() && matches!(name, "" | "." | "..")
}

/// What stands between two names.
fn is_between(letter: char) -> bool {
    letter == '/' || (cfg!(windows) && letter == '\\')
}

/// The path of the folder in which a path names something new. It is empty
/// where that is the folder the path begins at.
///
/// # Errors
///
/// [`ErrorCode::Exist`] when the last part is no name.
pub(super) fn parent(path: &str) -> FsResult<&str> {
    let path = path.trim_end_matches(is_between);
    let (parent, name) = match path.rfind(is_between) {
        // The letter between them is one byte.
        Some(between) => (&path[..=between], &path[between + 1..]),
        None => ("", path),
    };
    if matches!(name, "" | "." | "..") {
        return Err(ErrorCode::Exist.into());
    }
    Ok(parent)
}

/// Whether every call of Windows understands the same by a name. For some of
/// them `a.` is `a`, `aux.txt` is a device and `a:b` is a second content of
/// `a` that its length says nothing about. A plugin could remove one file and
/// have another one counted as gone, or make one that nobody can remove.
fn is_plain(name: &str) -> bool {
    if matches!(name, "" | "." | "..") {
        return true;
    }
    let stem = name.split('.').next().unwrap_or_default();
    !name.ends_with(['.', ' ']) && !name.contains(':') && !is_device(stem.trim_end())
}

fn is_device(stem: &str) -> bool {
    let stem = stem.to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) {
        return true;
    }
    let number = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    number.is_some_and(|number| {
        let mut letters = number.chars();
        let is_number = |letter: char| matches!(letter, '0'..='9' | '¹' | '²' | '³');
        letters.next().is_some_and(is_number) && letters.next().is_none()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_thing_lies_in_the_folder_before_its_name() {
        for (path, folder) in [
            ("new", ""),
            ("new//", ""),
            ("a/new", "a/"),
            ("a/../b/new/", "a/../b/"),
            ("/new", "/"),
        ] {
            assert_eq!(parent(path).expect("a name"), folder, "{path}");
        }
        for path in ["", ".", "/", "a/..", "a/./", "../"] {
            assert!(parent(path).is_err(), "{path}");
        }
        assert_eq!(parent("a\\new").is_ok_and(str::is_empty), !cfg!(windows));
    }

    #[test]
    fn a_path_that_ends_in_no_name_is_one_of_a_folder() {
        for path in ["x/", "x//", "x/./", "x/.", "a/..", ".", "..", "/", "./"] {
            assert!(is_of_folder(path), "{path}");
        }
        for path in ["", "x", "a/x", "./x", "x.", ".x", "a/..x"] {
            assert!(!is_of_folder(path), "{path}");
        }
        assert_eq!(is_of_folder("x\\"), cfg!(windows));
    }

    #[test]
    fn names_that_mean_something_else_to_windows_are_told_from_plain_ones() {
        for name in [
            "a",
            "a.txt",
            ".a",
            "a b",
            "auxiliary",
            "com",
            "com10",
            "nullen.x",
            "..",
            ".",
            "...a",
        ] {
            assert!(is_plain(name), "{name}");
        }
        for name in [
            "a.", "a ", "...", "aux", "AUX.txt", "nul .x", "Con", "com1", "lpt³.y", "a:b", "conin$",
        ] {
            assert!(!is_plain(name), "{name}");
        }
    }
}
