//! What the icon in the tray looks like and what its menu holds, on every
//! system: `os/tray.rs` shows it on Windows and macOS, `os/linux/tray.rs` on
//! Linux.

use crate::l10n::msg;
use crate::services::TrayEvent;

/// The side of a picture in pixels, and its RGBA rows from the top.
pub(super) type Picture = (u32, &'static [u8]);

/// The icon at every size the tray of Windows has from 100 to 300 %, the
/// smallest first.
pub(super) const PICTURES: [Picture; 8] = [
    (16, include_bytes!("../../res/tray/16.rgba")),
    (20, include_bytes!("../../res/tray/20.rgba")),
    (24, include_bytes!("../../res/tray/24.rgba")),
    (28, include_bytes!("../../res/tray/28.rgba")),
    (32, include_bytes!("../../res/tray/32.rgba")),
    (36, include_bytes!("../../res/tray/36.rgba")),
    (40, include_bytes!("../../res/tray/40.rgba")),
    (48, include_bytes!("../../res/tray/48.rgba")),
];

/// The ids of the entries of the menu.
pub(super) const OPEN: &str = "parties-open";
pub(super) const MUTE: &str = "parties-mute";
pub(super) const DEAFEN: &str = "parties-deafen";
pub(super) const QUIT: &str = "parties-quit";

/// The entries of the menu: the id of each and its text.
pub(super) fn entries() -> [(&'static str, &'static str); 4] {
    [
        (OPEN, msg::tray_open()),
        (MUTE, msg::tray_mute()),
        (DEAFEN, msg::tray_deafen()),
        (QUIT, msg::tray_quit()),
    ]
}

/// The event of an entry of the menu, by its id.
#[must_use]
pub(super) fn event_of(id: &str) -> Option<TrayEvent> {
    match id {
        OPEN => Some(TrayEvent::Open),
        MUTE => Some(TrayEvent::ToggleMute),
        DEAFEN => Some(TrayEvent::ToggleDeafen),
        QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}
