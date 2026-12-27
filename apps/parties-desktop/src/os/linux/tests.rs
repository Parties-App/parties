//! What the services of Linux do where there is no desktop.
//!
//! Whoever runs these tests may well sit at one. So those that would reach
//! it run in a process of their own that cannot ([`without_a_desktop`]).

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use super::clipboard::HeldClipboard;
use super::notifications::show_once;
use crate::os::{SystemDialogs, tray};
use crate::services::{Clipboard, FileDialogs, Notification, ServiceError};

/// Set in the process that has no desktop.
const WITHOUT_A_DESKTOP: &str = "PARTIES_TEST_WITHOUT_A_DESKTOP";

/// Runs `body` of the test called `name` in a process that finds neither a
/// display, nor the bus of the session with its portal, nor a program that
/// would show a dialog in their place (`zenity`).
fn without_a_desktop(name: &str, body: impl FnOnce()) {
    if std::env::var_os(WITHOUT_A_DESKTOP).is_some() {
        return body();
    }
    let empty = tempfile::tempdir().expect("a directory");
    let no_bus = format!("unix:path={}", empty.path().join("bus").display());
    passes(
        second_process(name)
            .env(WITHOUT_A_DESKTOP, "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env("XDG_RUNTIME_DIR", empty.path())
            .env("DBUS_SESSION_BUS_ADDRESS", no_bus)
            .env("PATH", empty.path()),
    );
}

/// This program again, for the one test called `name`.
fn second_process(name: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("this program"));
    command
        .args(["--exact", &format!("os::linux::tests::{name}")])
        .arg("--nocapture");
    command
}

/// Runs `command` and checks that its one test ran and passed.
fn passes(command: &mut Command) {
    let run = command.output().expect("started");
    let said = String::from_utf8_lossy(&run.stdout);
    // A name that fits no test would succeed too.
    assert!(
        run.status.success() && said.contains("1 passed"),
        "{said}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn there_is_no_tray_yet() {
    let made = tray::create(Arc::new(|event| panic!("nobody clicked: {event:?}")));
    assert_eq!(made, Err(ServiceError::Unsupported));
}

#[test]
fn a_copy_without_an_x_server_fails() {
    without_a_desktop("a_copy_without_an_x_server_fails", || {
        let clipboard = HeldClipboard::open();
        for _ in 0..2 {
            let copied = clipboard.set_text("a text");
            assert!(matches!(copied, Err(ServiceError::Failed(_))), "{copied:?}");
        }
    });
}

#[test]
fn a_dialog_without_a_portal_chooses_nothing() {
    without_a_desktop("a_dialog_without_a_portal_chooses_nothing", || {
        // As the client does: the runtime of `main`, and the way the shell
        // opens a dialog.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let asked = runtime.spawn_blocking(|| {
            assert_eq!(SystemDialogs.open_key_file(), None);
            assert_eq!(SystemDialogs.save_recovery_phrase("phrase.txt"), None);
            assert_eq!(SystemDialogs.open_picture(), None);
            assert!(SystemDialogs.open_attachments().is_empty());
            assert_eq!(SystemDialogs.save_download("file.txt"), None);
        });
        runtime.block_on(asked).expect("no panic");
    });
}

#[test]
fn a_notification_without_a_bus_fails_at_once() {
    without_a_desktop("a_notification_without_a_bus_fails_at_once", || {
        let started = std::time::Instant::now();
        let shown = show_once(&Notification {
            title: "Parties".to_owned(),
            body: "a text".to_owned(),
        });
        assert!(matches!(shown, Err(ServiceError::Failed(_))), "{shown:?}");
        assert!(started.elapsed() < std::time::Duration::from_secs(4));
    });
}

/// The files below `folder`, by their path in it.
fn files_below(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(next).expect("a directory") {
            let path = entry.expect("read").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).expect("below it");
                found.push(name.display().to_string());
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_client_registers_in_the_folders_of_the_user_and_nowhere_before_it_is_asked() {
    const NAME: &str =
        "a_client_registers_in_the_folders_of_the_user_and_nowhere_before_it_is_asked";
    let Some(home) = std::env::var_os("PARTIES_TEST_HOME") else {
        let home = tempfile::tempdir().expect("a directory");
        for (config, data) in [(".config", ".local/share"), ("own config", "own data")] {
            let home = home.path().join(config);
            std::fs::create_dir(&home).expect("made");
            let mut second = second_process(NAME);
            second.env("PARTIES_TEST_HOME", &home).env("HOME", &home);
            if config == ".config" {
                second
                    .env_remove("XDG_CONFIG_HOME")
                    .env_remove("XDG_DATA_HOME");
            } else {
                second
                    .env("XDG_CONFIG_HOME", home.join(config))
                    .env("XDG_DATA_HOME", home.join(data));
            }
            passes(&mut second);
            assert_eq!(
                files_below(&home),
                [
                    format!("{config}/autostart/org.parties.client.desktop"),
                    format!("{config}/mimeapps.list"),
                    format!("{data}/applications/org.parties.client.links.desktop"),
                ]
            );
        }
        return;
    };
    let (autostart, links) = super::registrations(Some(Path::new("/opt/parties")));
    assert_eq!(autostart.is_enabled(), Ok(false));
    assert!(files_below(Path::new(&home)).is_empty());
    autostart.set_enabled(true).expect("written");
    links.register().expect("written");
    assert_eq!(autostart.is_enabled(), Ok(true));

    // Of a program whose place is not known there is nothing to start.
    let (autostart, links) = super::registrations(None);
    assert_eq!(autostart.set_enabled(true), Err(ServiceError::Unsupported));
    assert_eq!(links.register(), Err(ServiceError::Unsupported));
}
