//! Where a client on Linux listens for a second start of itself.
//!
//! The temporary directory, which macOS gives to each user, is one that all
//! users share here: another account could take the name of the socket and of
//! its lock first. So both lie, in this order,
//!
//! 1. in `$XDG_RUNTIME_DIR`, the directory a session gives its user for
//!    sockets;
//! 2. in `/run/user/<uid>`, which is that directory for a program that was
//!    started without the variable, so that it meets the client of the
//!    session;
//! 3. in the data directory, on a system without either. It is the user's own
//!    as well; it comes last because it may lie on a network drive, where
//!    sockets and locks work badly, and may have a path that is too long for
//!    a socket. With such a path the client says that it runs without the
//!    check.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// How long the path of a socket may be: 108 bytes, with the zero at its end.
const MAX_SOCKET_PATH_LEN: usize = 107;

/// The path of the socket `name` of the client whose data directory is
/// `root`.
pub(crate) fn socket_path(root: &Path, name: &str) -> PathBuf {
    let user = rustix::process::geteuid().as_raw();
    let session = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let known = PathBuf::from(format!("/run/user/{user}"));
    choose(session.into_iter().chain([known]), user, root, name)
}

/// The socket in the first of `directories` that is `user`'s alone and gives
/// it a path that is not too long, or else in `root`.
fn choose(
    directories: impl IntoIterator<Item = PathBuf>,
    user: u32,
    root: &Path,
    name: &str,
) -> PathBuf {
    directories
        .into_iter()
        .filter(|directory| belongs_to(user, directory))
        .map(|directory| directory.join(name))
        .find(|path| path.as_os_str().len() <= MAX_SOCKET_PATH_LEN)
        .unwrap_or_else(|| root.join(name))
}

/// Whether nobody but `user` gets into `directory`.
fn belongs_to(user: u32, directory: &Path) -> bool {
    directory.is_absolute()
        && directory
            .metadata()
            .is_ok_and(|found| found.is_dir() && found.uid() == user && found.mode() & 0o077 == 0)
}

#[cfg(test)]
mod tests {
    use std::fs::{Permissions, create_dir, set_permissions, write};
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    const NAME: &str = "parties-0123456789abcdef.sock";

    /// A directory called `name` with the permissions `mode`.
    fn directory(parent: &Path, name: &str, mode: u32) -> PathBuf {
        let made = parent.join(name);
        create_dir(&made).expect("made");
        set_permissions(&made, Permissions::from_mode(mode)).expect("set");
        made
    }

    #[test]
    fn the_first_directory_nobody_else_gets_into_has_the_socket() {
        let temp = tempfile::tempdir().expect("a directory");
        let user = temp.path().metadata().expect("read").uid();
        let root = temp.path().join("data");
        let own = directory(temp.path(), "own", 0o700);
        let next = directory(temp.path(), "next", 0o700);
        let socket = |directories: &[&Path]| {
            choose(
                directories.iter().map(|one| one.to_path_buf()),
                user,
                &root,
                NAME,
            )
        };
        assert_eq!(socket(&[&own, &next]), own.join(NAME));

        // What is not the user's alone, or no directory, is passed over.
        for (name, mode) in [("shared", 0o777), ("readable", 0o755), ("group", 0o710)] {
            let open = directory(temp.path(), name, mode);
            assert_eq!(socket(&[&open, &next]), next.join(NAME), "{name}");
        }
        let file = temp.path().join("file");
        write(&file, "").expect("written");
        let missing = temp.path().join("missing");
        for other in [&file, &missing, Path::new(""), Path::new("relative")] {
            assert_eq!(socket(&[other, &next]), next.join(NAME), "{other:?}");
        }
        // So is one of another account.
        let of_nobody_here = choose([own.clone()], user + 1, &root, NAME);
        assert_eq!(of_nobody_here, root.join(NAME));
        assert_eq!(socket(&[]), root.join(NAME));
    }

    #[test]
    fn a_directory_whose_path_is_too_long_for_a_socket_is_passed_over() {
        let temp = tempfile::tempdir().expect("a directory");
        let user = temp.path().metadata().expect("read").uid();
        let room = MAX_SOCKET_PATH_LEN - temp.path().as_os_str().len() - 2 - NAME.len();
        let longest = directory(temp.path(), &"l".repeat(room), 0o700);
        let too_long = directory(temp.path(), &"x".repeat(room + 1), 0o700);
        let root = temp.path();
        let chosen = choose([too_long.clone(), longest.clone()], user, root, NAME);
        assert_eq!(chosen, longest.join(NAME));
        // The system says the same about the two.
        let bind = std::os::unix::net::UnixListener::bind::<PathBuf>;
        assert!(bind(chosen).is_ok());
        assert!(bind(too_long.join(NAME)).is_err());
    }
}
