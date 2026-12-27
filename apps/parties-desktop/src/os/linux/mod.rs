//! The services of the client on Linux, as far as there are any
//! (`docs/architecture/19-linux-client.md` has the plan for the rest).
//!
//! | Module | What it is |
//! |---|---|
//! | [`autostart`] | Starts the client at sign-in, by a file in the user's configuration |
//! | [`clipboard`] | The clipboard, held open while the client runs |
//! | [`display`] | X11 for the window wherever it is there, and the environment for the programs the client starts |
//! | [`links`] | Opens `parties://` links with the client |
//! | [`monitors`] | Which places are on a monitor |
//! | [`notifications`] | Shows notifications, and why the client could not start |
//! | [`opener`] | Opens an address or a folder with the program the desktop has for it |
//! | [`tray`] | No tray yet: a close of the window quits |
//!
//! What [`autostart`] and [`links`] write is a desktop file
//! (`desktop_entry`), written as `files` does and started as `program` says.

use std::path::Path;
use std::sync::Arc;

use crate::os::Unsupported;
use crate::services::{Autostart, LinkHandler, Notifier};

pub mod autostart;
pub mod clipboard;
mod desktop_entry;
pub mod display;
mod files;
pub mod links;
pub mod monitors;
pub mod notifications;
pub mod opener;
mod program;
pub mod tray;

/// What registers the client that runs as `executable` with the desktop of
/// the user. Nothing is written yet.
pub(super) fn registrations(
    executable: Option<&Path>,
) -> (Arc<dyn Autostart>, Arc<dyn LinkHandler>) {
    let env = |name: &str| std::env::var_os(name);
    let config = files::folder(env, "XDG_CONFIG_HOME", ".config");
    let data = files::folder(env, "XDG_DATA_HOME", ".local/share");
    let (Some(executable), Some(config), Some(data)) = (executable, config, data) else {
        return (Arc::new(Unsupported), Arc::new(Unsupported));
    };
    let program = program::to_start(executable, env);
    (
        Arc::new(autostart::AutostartFile::new(&config, &program)),
        Arc::new(links::SchemeHandler::new(&data, &config, &program)),
    )
}

/// The notifications of the desktop.
pub(super) fn notifier() -> Arc<dyn Notifier> {
    match notifications::DesktopNotifier::start() {
        Ok(notifier) => Arc::new(notifier),
        Err(error) => {
            tracing::warn!(%error, "the notifications could not be started");
            Arc::new(Unsupported)
        }
    }
}

#[cfg(test)]
mod tests;
