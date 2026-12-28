//! The services of the client on Linux, as far as there are any
//! (`docs/architecture/19-linux-client.md` has the plan for the rest).
//!
//! | Module | What it is |
//! |---|---|
//! | [`autostart`] | Starts the client at sign-in, by a file in the user's configuration |
//! | [`awake`] | Keeps the computer awake during a call |
//! | [`clipboard`] | The clipboard, held open while the client runs |
//! | [`display`] | X11 for the window wherever it is there, and the environment for the programs the client starts |
//! | [`front`] | Who has the keyboard, and who gets it |
//! | [`keys`] | The keys and the buttons of the mouse that are down, by the X server |
//! | [`languages`] | The languages the user reads |
//! | [`links`] | Opens `parties://` links with the client |
//! | [`memory`] | The memory of the process |
//! | [`monitors`] | Which places are on a monitor |
//! | [`notifications`] | Shows notifications, and why the client could not start |
//! | [`opener`] | Opens an address or a folder with the program the desktop has for it |
//! | [`tray`] | The icon in the tray, where the desktop has one |
//! | [`window_icon`] | The icon of the windows |
//!
//! What [`autostart`] and [`links`] write is a desktop file
//! (`desktop_entry`), written as `files` does and started as `program` says.
//! What asks the desktop over D-Bus does it as `bus` says.

use std::path::Path;
use std::sync::Arc;

use parties_ui::model::{KeyReader, Unread};

use crate::os::Unsupported;
use crate::services::{Autostart, LinkHandler, Notifier, Wakefulness};

pub mod autostart;
pub mod awake;
mod bus;
pub mod clipboard;
mod desktop_entry;
pub mod display;
mod files;
pub mod front;
pub mod keys;
pub mod languages;
pub mod links;
pub mod memory;
pub mod monitors;
pub mod notifications;
pub mod opener;
mod program;
pub mod tray;
pub mod window_icon;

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

/// The keys of the machine, as far as the session lets a program have them,
/// or why it does not.
pub(super) fn keys() -> Result<keys::SystemKeys, Unread> {
    let reader = display::key_reader();
    match reader {
        KeyReader::Nobody(why) => {
            tracing::info!("this session lets nobody read the keys: there is no X server to ask");
            return Err(why);
        }
        KeyReader::Everywhere => {
            tracing::info!("this session lets the client read the keys everywhere")
        }
        KeyReader::InFront | KeyReader::InFrontForGood => {
            tracing::info!("this session lets the client read the keys only while it is in front");
        }
    }
    Ok(keys::SystemKeys::new(reader))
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

/// What keeps the computer awake.
pub(super) fn wakefulness() -> Arc<dyn Wakefulness> {
    match awake::DesktopWakefulness::start() {
        Ok(wakefulness) => Arc::new(wakefulness),
        Err(error) => {
            tracing::warn!(%error, "the desktop cannot be asked to keep the computer awake");
            Arc::new(Unsupported)
        }
    }
}

#[cfg(test)]
mod tests;
