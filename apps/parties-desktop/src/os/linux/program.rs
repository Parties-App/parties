//! Which program the desktop is told to start: the file the user has, which
//! for an AppImage is not the executable that runs.
//!
//! An AppImage mounts itself and starts the client from there. The mount is
//! gone when the client ends, so a desktop file with that path would start
//! nothing. The runtime of the AppImage names the file in `APPIMAGE` and the
//! mount in `APPDIR` (read in `type2-runtime`, `runtime.c`; unpacked and run
//! with `--appimage-extract-and-run` it sets both as well).
//!
//! Every program started from an AppImage inherits the two, a client that
//! was installed in another way among them: from a terminal that is an
//! AppImage, for one. So they count only for an executable that lies in that
//! mount.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The file to start for the client that runs as `executable`, by the
/// environment `env` of its process.
pub(super) fn to_start(executable: &Path, env: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let absolute = |name| {
        env(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    // The system gives the path of the executable without links.
    let mount = absolute("APPDIR").and_then(|mount| mount.canonicalize().ok());
    match (absolute("APPIMAGE"), mount) {
        (Some(image), Some(mount)) if executable.starts_with(&mount) => image,
        _ => executable.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_is_started_by_its_file_and_nothing_else_is() {
        let temp = tempfile::tempdir().expect("a directory");
        let temp = temp.path().canonicalize().expect("it is there");
        let mount = temp.join(".mount_PartieXyz");
        std::fs::create_dir(&mount).expect("made");
        let linked = temp.join("linked");
        std::os::unix::fs::symlink(&mount, &linked).expect("linked");
        let inside = mount.join("usr/bin/parties");
        let image = temp.join("My Apps/Parties.AppImage");

        let started = |executable: &Path, image: Option<&Path>, mount: Option<&Path>| {
            to_start(executable, |name| {
                match name {
                    "APPIMAGE" => image,
                    "APPDIR" => mount,
                    other => panic!("{other} was asked for"),
                }
                .map(|path| path.as_os_str().to_owned())
            })
        };
        assert_eq!(started(&inside, Some(&image), Some(&mount)), image);
        assert_eq!(started(&inside, Some(&image), Some(&linked)), image);

        // Installed, and started from another program's AppImage.
        let installed = Path::new("/usr/bin/parties");
        assert_eq!(started(installed, Some(&image), Some(&mount)), installed);
        // An environment that says half of it, or nothing.
        let relative = Some(Path::new("Parties.AppImage"));
        for (image, mount) in [
            (None, None),
            (Some(&*image), None),
            (None, Some(&*mount)),
            (relative, Some(&*mount)),
            (Some(&*image), Some(Path::new(""))),
        ] {
            assert_eq!(started(&inside, image, mount), inside, "{image:?}");
        }
    }
}
