//! What a shortcut can do: the rows of the Hotkeys page.

use super::InputMode;
use crate::msg;

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    PushToTalk,
    ToggleMute,
    ToggleDeafen,
    ToggleScreenShare,
    ShareActiveWindow,
    ToggleCamera,
    DiagnosticsOverlay,
    PushToMute,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 8] = [
        Self::PushToTalk,
        Self::ToggleMute,
        Self::ToggleDeafen,
        Self::ToggleScreenShare,
        Self::ShareActiveWindow,
        Self::ToggleCamera,
        Self::DiagnosticsOverlay,
        Self::PushToMute,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::PushToTalk => msg::hotkey_push_to_talk(),
            Self::ToggleMute => msg::hotkey_toggle_mute(),
            Self::ToggleDeafen => msg::hotkey_toggle_deafen(),
            Self::ToggleScreenShare => msg::hotkey_toggle_share(),
            Self::ShareActiveWindow => msg::hotkey_share_window(),
            Self::ToggleCamera => msg::hotkey_toggle_camera(),
            Self::DiagnosticsOverlay => msg::hotkey_diagnostics(),
            Self::PushToMute => msg::hotkey_push_to_mute(),
        }
    }

    /// The line under the name.
    pub fn hint(self) -> &'static str {
        match self {
            Self::PushToTalk => msg::hotkey_push_to_talk_hint(),
            Self::ToggleMute => msg::hotkey_toggle_mute_hint(),
            Self::ToggleDeafen => msg::hotkey_toggle_deafen_hint(),
            Self::ToggleScreenShare => msg::hotkey_toggle_share_hint(),
            Self::ShareActiveWindow => msg::hotkey_share_window_hint(),
            Self::ToggleCamera => msg::hotkey_toggle_camera_hint(),
            Self::DiagnosticsOverlay => msg::hotkey_diagnostics_hint(),
            Self::PushToMute => msg::hotkey_push_to_mute_hint(),
        }
    }

    /// A short name for element ids: "toggle-mute".
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PushToTalk => "push-to-talk",
            Self::ToggleMute => "toggle-mute",
            Self::ToggleDeafen => "toggle-deafen",
            Self::ToggleScreenShare => "toggle-screen-share",
            Self::ShareActiveWindow => "share-active-window",
            Self::ToggleCamera => "toggle-camera",
            Self::DiagnosticsOverlay => "diagnostics-overlay",
            Self::PushToMute => "push-to-mute",
        }
    }

    /// The one input mode an action that is held counts in; a toggle
    /// counts in both.
    pub(super) const fn held_in(self) -> Option<InputMode> {
        match self {
            Self::PushToTalk => Some(InputMode::PushToTalk),
            Self::PushToMute => Some(InputMode::VoiceActivity),
            _ => None,
        }
    }
}
