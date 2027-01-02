//! The services of [`crate::services`] on a real system.
//!
//! [`system`] puts them together for `main`. Some are the same on every
//! desktop because a cross-platform crate does the work (the file dialogs,
//! the time zone; on Windows and macOS the clipboard and the tray too); the
//! rest is in [`windows`], the passkeys and security keys of the system among
//! it (`windows::webauthn`; another system has none yet, and the window says
//! so when one is asked for), in `macos`, and in `linux`, which does not have
//! all of it yet. What a system lacks answers [`ServiceError::Unsupported`], which the
//! shell logs and lives with.
//!
//! **Nearly nothing in this module has run in a test.** An item here reaches
//! the user's desktop (the clipboard, a dialog, the registry, the tray, a
//! toast, the speakers), and the tests of this crate do not. What is pure
//! in them (the commands of the registry, the mapping of keys, the menu's
//! events, the picture of the icon) is tested next to it. The exceptions are
//! what Linux writes and what it says over D-Bus, whose other end their tests
//! bring themselves; three of macOS: what it starts at sign-in and how it installs an update,
//! which work on files, and their tests give them files of their own; and
//! the window of a popped-out stream, whose test (`tests/stream_window.rs`)
//! puts windows of its own on the desktop, wholly transparent. And two of
//! Windows: the client's window in full screen and the icon of its windows,
//! whose tests (`tests/full_screen.rs`, `tests/window_icon.rs`) have a
//! desktop of their own for it. The tests of Linux ask for a clipboard and
//! for dialogs where there is no desktop.

use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(any(windows, target_os = "macos"))]
use std::sync::{Mutex, PoisonError};

use parties_audio::device::SystemBackend;
use parties_shell::file_names::suggested_file_name;
use parties_ui::live::authenticator::Authenticator;
use parties_ui::model::Unread;
#[cfg(windows)]
use parties_ui::window::Screens;
#[cfg(not(target_os = "linux"))]
use parties_ui::window::open_url;
use parties_ui::window::{AskScreens, HoldShape, StreamWindows};

use crate::cues::{CueDevices, CueOutput};
use crate::hotkeys::KeySource;
use crate::l10n::msg;
use crate::platform::VideoChoice;
#[cfg(any(windows, target_os = "macos"))]
use crate::policy::Awake;
#[cfg(any(windows, target_os = "macos"))]
use crate::services::{Autostart, LinkHandler, Wakefulness};
use crate::services::{
    Browser, Clipboard, CueSink, FileDialogs, FileManager, Notifier, ServiceError, Services,
    TimeZone, WindowControl,
};
use crate::updates::Installer;

mod absent;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
mod main_window;
#[cfg(unix)]
pub mod signals;
#[cfg(any(windows, target_os = "macos"))]
pub mod tray;
#[cfg(target_os = "linux")]
pub use linux::tray;
mod tray_face;
#[cfg(windows)]
pub mod windows;

pub use self::absent::{NoCues, NoNotifications, Unsupported};
pub use self::main_window::{SystemWindow, change_full_screen};

/// The clipboard of the system, through `arboard`. Linux has its own
/// (`linux::clipboard`): there a text would be gone with the clipboard.
#[cfg(not(target_os = "linux"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClipboard;

#[cfg(not(target_os = "linux"))]
impl Clipboard for SystemClipboard {
    fn set_text(&self, text: &str) -> Result<(), ServiceError> {
        // Opened for the one text and closed again: the clipboard is the
        // system's, not the client's to hold.
        arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(text))
            .map_err(ServiceError::failed)
    }
}

/// The file dialogs of the system, through `rfd`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDialogs;

impl FileDialogs for SystemDialogs {
    fn open_key_file(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_key_file())
            .add_filter(msg::files_text(), &["txt"])
            .add_filter(msg::files_all(), &["*"])
            .pick_file()
    }

    fn save_recovery_phrase(&self, suggested: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_save_phrase())
            .set_file_name(suggested)
            .add_filter(msg::files_text(), &["txt"])
            .save_file()
    }

    fn open_picture(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_picture())
            .add_filter(
                msg::files_pictures(),
                &["png", "jpg", "jpeg", "webp", "gif"],
            )
            .pick_file()
    }

    fn open_attachments(&self) -> Vec<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_attach())
            .pick_files()
            .unwrap_or_default()
    }

    fn open_plugin(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_plugin())
            .add_filter(msg::files_plugins(), &["pplug"])
            .pick_file()
    }

    fn save_download(&self, suggested: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(msg::dialog_save_file())
            // The name is another member's text: cleaned, never a path.
            .set_file_name(suggested_file_name(suggested))
            .save_file()
    }
}

/// The file manager of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFiles;

impl FileManager for SystemFiles {
    fn open_folder(&self, path: &Path) -> Result<(), ServiceError> {
        #[cfg(target_os = "linux")]
        return linux::opener::open(path.as_os_str());
        // Started and left alone: the file manager is its own program.
        #[cfg(not(target_os = "linux"))]
        std::process::Command::new(if cfg!(windows) {
            "explorer.exe"
        } else {
            "open"
        })
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(ServiceError::failed)
    }
}

/// The browser of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemBrowser;

impl Browser for SystemBrowser {
    fn open(&self, address: &str) -> Result<(), ServiceError> {
        #[cfg(windows)]
        let _apartment = native::apartment::Apartment::enter();
        #[cfg(target_os = "linux")]
        return linux::opener::open(address.as_ref());
        #[cfg(not(target_os = "linux"))]
        open_url(address).map_err(ServiceError::failed)
    }
}

/// Keeps the computer awake as the system lets a program ask for it. Linux
/// has its own (`linux::awake`), which asks from a thread.
#[cfg(any(windows, target_os = "macos"))]
#[derive(Debug, Default)]
pub struct SystemWakefulness {
    asked: Mutex<Option<native::StayAwake>>,
}

#[cfg(target_os = "macos")]
use macos::native;
#[cfg(windows)]
use windows::win32 as native;

#[cfg(any(windows, target_os = "macos"))]
impl Wakefulness for SystemWakefulness {
    fn stay(&self, awake: Awake) -> Result<(), ServiceError> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        // The new one is asked for before the old one ends.
        let new = match awake {
            Awake::No => None,
            Awake::System => Some(native::StayAwake::ask(false)?),
            Awake::Screen => Some(native::StayAwake::ask(true)?),
        };
        *asked = new;
        Ok(())
    }
}

/// The time zone the system is set to.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemZone;

impl TimeZone for SystemZone {
    fn offset_seconds(&self, unix_ms: i64) -> i32 {
        time::OffsetDateTime::from_unix_timestamp(unix_ms.div_euclid(1000))
            .ok()
            .and_then(|instant| time::UtcOffset::local_offset_at(instant).ok())
            .map_or(0, time::UtcOffset::whole_seconds)
    }
}

/// Keeps the windows of popped-out streams, each in the proportions of its
/// picture while one of its edges is dragged, which the toolkit cannot.
/// `None` on a system that has no such thing yet.
#[must_use]
pub fn hold_shape() -> Option<HoldShape> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        #[cfg(target_os = "macos")]
        use macos::stream_window as shell;
        use parties_ui::model::PopOutPlace;
        #[cfg(windows)]
        use windows::win32::stream_window as shell;
        Some(Arc::new(|window, proportions| {
            window.is_some_and(|window| {
                if !shell::hold_shape(
                    window,
                    proportions,
                    PopOutPlace::MIN_WIDTH,
                    PopOutPlace::MAX_WIDTH,
                ) {
                    tracing::warn!("the window of the stream takes any shape");
                }
                true
            })
        }))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// What the system does for the windows of popped-out streams: it holds each in
/// shape ([`hold_shape`]) and says where the screens are and how much of them
/// the taskbar, or the Dock and the menu bar, leaves.
#[must_use]
pub fn stream_windows() -> StreamWindows {
    #[cfg(windows)]
    let screens: Option<AskScreens> = Some(Arc::new(|| {
        Some(Screens {
            monitors: windows::win32::monitors::monitors(),
            pixels: 1.0,
        })
    }));
    #[cfg(target_os = "macos")]
    let screens: Option<AskScreens> = Some(Arc::new(macos::app::screens_of_the_windows));
    #[cfg(not(any(windows, target_os = "macos")))]
    let screens: Option<AskScreens> = None;
    StreamWindows {
        hold_shape: hold_shape(),
        screens,
    }
}

/// Whether the client that runs `executable` is where an update can replace
/// it. A copy started from a build directory or from an archive is not.
#[must_use]
pub fn is_installed(executable: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return macos::installer::is_installed(executable);
    #[cfg(not(target_os = "macos"))]
    parties_update::desktop::is_installed(executable)
}

/// How the services of the system are set up.
#[derive(Clone, Debug)]
pub struct SystemOptions {
    /// Watch the keyboard and the mouse for the global shortcuts.
    pub hotkeys: bool,
    /// Play the interface sounds on the machine's output.
    pub sounds: bool,
    /// Show notifications of the system.
    pub notifications: bool,
    /// The video this client runs on: it says what cannot be shared.
    pub video: VideoChoice,
    /// Whether this client may register itself with the system.
    pub may_register: bool,
    /// The executable the autostart entry and the link handler start;
    /// `None` when the system does not say where this program is.
    pub executable: Option<PathBuf>,
}

/// The languages the user set in the system, as tags, best first.
#[must_use]
pub fn languages() -> Vec<String> {
    #[cfg(windows)]
    return windows::win32::languages::preferred_languages();
    #[cfg(target_os = "macos")]
    return macos::app::preferred_languages();
    #[cfg(target_os = "linux")]
    return linux::languages::preferred_languages(|name| std::env::var(name).ok());
}

/// The keys as `source` reads them, unless this run leaves them alone.
fn read_by(
    options: &SystemOptions,
    source: impl KeySource + 'static,
) -> Result<Box<dyn KeySource>, Unread> {
    if options.hotkeys {
        Ok(Box::new(source))
    } else {
        Err(Unread::OffForThisRun)
    }
}

/// The services of the system, and the main window among them for `main`
/// to attach the real one to.
#[must_use]
pub fn system(options: &SystemOptions) -> (Services, Arc<SystemWindow>) {
    let window = Arc::new(SystemWindow::default());
    let cues: Arc<dyn CueSink> = if options.sounds {
        // The backend is made on the cue thread, which owns it from then
        // on; making it opens no device.
        match CueOutput::start(Box::new(|| CueDevices {
            backend: Box::new(SystemBackend::new()),
            pace: None,
        })) {
            Ok(output) => Arc::new(output),
            Err(error) => {
                tracing::warn!(%error, "the interface sounds could not be started");
                Arc::new(NoCues)
            }
        }
    } else {
        Arc::new(NoCues)
    };

    #[cfg(windows)]
    let (keys, autostart, links, notifier) = {
        let keys = read_by(options, windows::keys::SystemKeys);
        let (autostart, links): (Arc<dyn Autostart>, Arc<dyn LinkHandler>) =
            match &options.executable {
                Some(executable) => (
                    Arc::new(windows::registry::RunKeyAutostart::new(executable)),
                    Arc::new(windows::registry::SchemeHandler::new(executable)),
                ),
                None => (Arc::new(Unsupported), Arc::new(Unsupported)),
            };
        let notifier: Arc<dyn Notifier> = if options.notifications {
            Arc::new(windows::toast::ToastNotifier::new(
                options.may_register,
                options.executable.as_deref(),
            ))
        } else {
            Arc::new(NoNotifications)
        };
        (keys, autostart, links, notifier)
    };
    #[cfg(target_os = "macos")]
    let (keys, autostart, links, notifier) = {
        let keys = read_by(options, macos::keys::SystemKeys);
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
        let autostart: Arc<dyn Autostart> = match (&options.executable, home) {
            (Some(executable), Some(home)) => Arc::new(macos::launch_agent::LaunchAgent::new(
                Path::new(&home),
                executable,
            )),
            _ => Arc::new(Unsupported),
        };
        let links: Arc<dyn LinkHandler> = Arc::new(macos::app::BundleLinks);
        let notifier: Arc<dyn Notifier> = if options.notifications {
            Arc::new(macos::notifications::SystemNotifier::default())
        } else {
            Arc::new(NoNotifications)
        };
        (keys, autostart, links, notifier)
    };
    #[cfg(target_os = "linux")]
    let (keys, autostart, links, notifier) = {
        let (autostart, links) = linux::registrations(options.executable.as_deref());
        let notifier: Arc<dyn Notifier> = if options.notifications {
            linux::notifier()
        } else {
            Arc::new(NoNotifications)
        };
        let keys = linux::keys().and_then(|source| read_by(options, source));
        (keys, autostart, links, notifier)
    };

    // Nothing of the system is loaded or asked here: the first request
    // for a passkey or a hardware key does that.
    #[cfg(windows)]
    let authenticator: Option<Arc<dyn Authenticator>> = Some(Arc::new(
        windows::webauthn::SystemAuthenticator::new(Arc::clone(&window)),
    ));
    #[cfg(not(windows))]
    let authenticator: Option<Arc<dyn Authenticator>> = None;

    #[cfg(windows)]
    let installer: Arc<dyn Installer> = Arc::new(windows::installer::SystemInstaller);
    #[cfg(target_os = "macos")]
    let installer: Arc<dyn Installer> = match &options.executable {
        Some(executable) => Arc::new(macos::installer::SystemInstaller::new(executable)),
        None => Arc::new(Unsupported),
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let installer: Arc<dyn Installer> = Arc::new(Unsupported);

    #[cfg(target_os = "linux")]
    let clipboard: Arc<dyn Clipboard> = Arc::new(linux::clipboard::HeldClipboard::open());
    #[cfg(not(target_os = "linux"))]
    let clipboard: Arc<dyn Clipboard> = Arc::new(SystemClipboard);

    #[cfg(target_os = "linux")]
    let wakefulness = linux::wakefulness();
    #[cfg(not(target_os = "linux"))]
    let wakefulness = Arc::new(SystemWakefulness::default());

    let services = Services {
        clipboard,
        dialogs: Arc::new(SystemDialogs),
        keys,
        autostart,
        links,
        notifier,
        cues,
        files: Arc::new(SystemFiles),
        browser: Arc::new(SystemBrowser),
        wakefulness,
        time_zone: Arc::new(SystemZone),
        window: Arc::clone(&window) as Arc<dyn WindowControl>,
        installer,
        languages: languages(),
        authenticator,
        unavailable_actions: options.video.unavailable_actions(),
    };
    (services, window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_answers_within_what_a_zone_can_be() {
        // Reads the system's setting and nothing else. Any answer between
        // the two ends of the world is right; an instant outside what a
        // date can be is "no offset".
        let now = 1_780_000_000_000;
        let offset = SystemZone.offset_seconds(now);
        assert!((-18 * 3600..=18 * 3600).contains(&offset), "{offset}");
        assert_eq!(SystemZone.offset_seconds(i64::MAX), 0);
        assert_eq!(SystemZone.offset_seconds(i64::MIN), 0);
    }

    #[test]
    fn a_run_that_leaves_the_keys_alone_says_so() {
        let read = |hotkeys| {
            let options = SystemOptions {
                hotkeys,
                sounds: false,
                notifications: false,
                video: VideoChoice::Synthetic,
                may_register: false,
                executable: None,
            };
            read_by(&options, crate::services::fake::FakeKeys::default()).err()
        };
        assert_eq!(read(true), None);
        assert_eq!(read(false), Some(Unread::OffForThisRun));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_system_takes_every_wish_to_stay_awake() {
        let system = SystemWakefulness::default();
        for awake in [Awake::System, Awake::Screen, Awake::System, Awake::No] {
            assert_eq!(system.stay(awake), Ok(()), "{awake:?}");
        }
    }
}
