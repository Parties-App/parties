//! The start at sign-in on Linux: a desktop file in the folder `autostart` of
//! the user's configuration, which the session reads when it begins.
//!
//! `TryExec` names the program once more: a session passes over an entry
//! whose program is gone, so what is left of a client that was removed or
//! moved does nothing.
//!
//! The tools of the desktops switch an entry off by a key in it. That is a
//! choice of the user, and only the switch in Settings takes it back: such an
//! entry counts as there, so that a start of the client leaves it alone, as
//! Windows keeps the choice of its own tool beside the `Run` key.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{desktop_entry, files};
use crate::services::{Autostart, ServiceError};

/// The file, named after the identifier the client has on a Mac.
const FILE: &str = "org.parties.client.desktop";

/// The autostart entry of the current user.
#[derive(Clone, Debug)]
pub struct AutostartFile {
    file: PathBuf,
    program: PathBuf,
}

impl AutostartFile {
    /// The entry that starts `program`, in the configuration folder `config`.
    #[must_use]
    pub fn new(config: &Path, program: &Path) -> Self {
        Self {
            file: config.join("autostart").join(FILE),
            program: program.to_owned(),
        }
    }

    fn exec(&self) -> Result<String, ServiceError> {
        desktop_entry::exec(&self.program, "--autostart")
    }
}

impl Autostart for AutostartFile {
    fn is_enabled(&self) -> Result<bool, ServiceError> {
        let exec = self.exec()?;
        // An entry that starts another executable (the client was moved) is
        // not this client's: it reads as missing and is written anew. So is
        // one that cannot be read. One that is switched off stays, wherever
        // the client was when it was written.
        Ok(files::read(&self.file).is_ok_and(|text| {
            let entry = desktop_entry::keys(&text);
            entry.get("Exec") == Some(&exec) || is_switched_off(&entry)
        }))
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), ServiceError> {
        if enabled {
            let text = desktop_entry::text(&[
                ("Type", "Application"),
                ("Name", "Parties"),
                ("TryExec", desktop_entry::path(&self.program)?),
                ("Exec", &self.exec()?),
            ]);
            return files::replace(&self.file, &text).map_err(ServiceError::failed);
        }
        match std::fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(ServiceError::failed(error))
            }
            _ => Ok(()),
        }
    }
}

/// Whether a tool of the desktop switched the entry off: by the key of the
/// specification, or by the one GNOME has for it.
fn is_switched_off(entry: &HashMap<&str, String>) -> bool {
    let says = |key: &str, value: &str| entry.get(key).is_some_and(|found| found == value);
    says("Hidden", "true") || says("X-GNOME-Autostart-enabled", "false")
}

#[cfg(test)]
mod tests {
    use std::fs::{read_to_string, write};

    use super::*;
    use crate::policy::{AutostartStep, autostart_step};

    /// What a start of the client does with its entry when the setting is
    /// `wanted`.
    fn step(entry: &AutostartFile, wanted: bool) -> AutostartStep {
        autostart_step(true, wanted, entry.is_enabled().expect("a path"))
    }

    #[test]
    fn the_entry_comes_and_goes_with_the_switch() {
        let config = tempfile::tempdir().expect("a directory");
        let entry = AutostartFile::new(config.path(), Path::new("/home/one/My $Apps/parties"));
        assert_eq!(entry.is_enabled(), Ok(false));
        entry.set_enabled(false).expect("nothing to remove");
        entry.set_enabled(true).expect("written");
        assert_eq!(entry.is_enabled(), Ok(true));
        assert_eq!(
            read_to_string(config.path().join("autostart/org.parties.client.desktop")).unwrap(),
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Parties\n\
             TryExec=/home/one/My $Apps/parties\n\
             Exec=\"/home/one/My \\\\$Apps/parties\" --autostart\n"
        );

        // A client that was moved writes its own.
        let moved = AutostartFile::new(config.path(), Path::new("/opt/parties"));
        assert_eq!(moved.is_enabled(), Ok(false));
        moved.set_enabled(true).expect("written");
        assert_eq!(moved.is_enabled(), Ok(true));
        assert_eq!(entry.is_enabled(), Ok(false));
        moved.set_enabled(false).expect("removed");
        assert_eq!(moved.is_enabled(), Ok(false));
        let left = std::fs::read_dir(config.path().join("autostart")).unwrap();
        assert_eq!(left.count(), 0);
    }

    #[test]
    fn a_start_leaves_an_entry_alone_that_the_desktop_switched_off() {
        let config = tempfile::tempdir().expect("a directory");
        let entry = AutostartFile::new(config.path(), Path::new("/opt/parties"));
        let moved = AutostartFile::new(config.path(), Path::new("/opt/new/parties"));
        entry.set_enabled(true).expect("written");
        let text = read_to_string(&entry.file).expect("there");
        for off in ["Hidden=true\n", "X-GNOME-Autostart-enabled=false\n"] {
            write(&entry.file, format!("{text}{off}")).expect("written");
            for client in [&entry, &moved] {
                assert_eq!(step(client, true), AutostartStep::Keep, "{off}");
                // With the setting off there is to be no entry at all.
                assert_eq!(step(client, false), AutostartStep::Disable, "{off}");
            }

            // The switch in Settings writes it anew.
            entry.set_enabled(true).expect("written");
            assert_eq!(read_to_string(&entry.file).expect("there"), text);
        }
        for on in [
            "Hidden=false\nX-GNOME-Autostart-enabled=true\n",
            // In another group it says nothing of the entry.
            "[Another]\nHidden=true\nX-GNOME-Autostart-enabled=false\n",
        ] {
            write(&entry.file, format!("{text}{on}")).expect("written");
            assert_eq!(step(&entry, true), AutostartStep::Keep, "{on}");
            assert_eq!(step(&moved, true), AutostartStep::Enable, "{on}");
        }
    }

    #[test]
    fn a_damaged_entry_is_written_anew() {
        let config = tempfile::tempdir().expect("a directory");
        let entry = AutostartFile::new(config.path(), Path::new("/opt/parties"));
        entry.set_enabled(true).expect("written");
        for damaged in [&b"\xff\xfe"[..], b"", b"[Desktop Entry]\nExec"] {
            write(&entry.file, damaged).expect("written");
            assert_eq!(step(&entry, true), AutostartStep::Enable);
        }
    }

    #[test]
    fn a_program_no_desktop_file_can_name_leaves_no_file() {
        let config = tempfile::tempdir().expect("a directory");
        let entry = AutostartFile::new(config.path(), Path::new("/a=b/parties"));
        assert!(entry.is_enabled().is_err());
        assert!(entry.set_enabled(true).is_err());
        assert!(!config.path().join("autostart").exists());
    }
}
