//! What the shortcuts do: the names the database and the Hotkeys page have
//! for it, and what of it this client cannot do.

use parties_store::settings::{HotkeyAction, HotkeySettings};
use parties_ui::model;

/// The action of the Hotkeys page as the database names it.
pub(super) const fn stored(action: model::HotkeyAction) -> HotkeyAction {
    match action {
        model::HotkeyAction::PushToTalk => HotkeyAction::PushToTalk,
        model::HotkeyAction::ToggleMute => HotkeyAction::ToggleMute,
        model::HotkeyAction::ToggleDeafen => HotkeyAction::ToggleDeafen,
        model::HotkeyAction::ToggleScreenShare => HotkeyAction::ToggleScreenShare,
        model::HotkeyAction::ShareActiveWindow => HotkeyAction::ShareActiveWindow,
        model::HotkeyAction::ToggleCamera => HotkeyAction::ToggleCamera,
        model::HotkeyAction::DiagnosticsOverlay => HotkeyAction::DiagnosticsOverlay,
        model::HotkeyAction::PushToMute => HotkeyAction::PushToMute,
    }
}

/// The action of the database as the Hotkeys page names it.
pub(super) const fn shown(action: HotkeyAction) -> model::HotkeyAction {
    match action {
        HotkeyAction::PushToTalk => model::HotkeyAction::PushToTalk,
        HotkeyAction::ToggleMute => model::HotkeyAction::ToggleMute,
        HotkeyAction::ToggleDeafen => model::HotkeyAction::ToggleDeafen,
        HotkeyAction::ToggleScreenShare => model::HotkeyAction::ToggleScreenShare,
        HotkeyAction::ShareActiveWindow => model::HotkeyAction::ShareActiveWindow,
        HotkeyAction::ToggleCamera => model::HotkeyAction::ToggleCamera,
        HotkeyAction::DiagnosticsOverlay => model::HotkeyAction::DiagnosticsOverlay,
        HotkeyAction::PushToMute => model::HotkeyAction::PushToMute,
    }
}

/// The actions this client cannot do on its system. Their keys stay in the
/// database, for a client that can, and are not in force.
#[derive(Clone, Copy, Debug)]
pub(super) struct Unavailable(pub(super) &'static [model::HotkeyAction]);

impl Unavailable {
    pub(super) fn has(self, action: HotkeyAction) -> bool {
        self.0.contains(&shown(action))
    }

    /// Takes the keys away from every action the page has a row for.
    pub(super) fn clear_the_others(self, settings: &mut HotkeySettings) {
        let before = settings.clone();
        settings.clear();
        for action in self.0.iter().copied().map(stored) {
            settings.set(action, before.chord(action).cloned());
        }
    }
}
