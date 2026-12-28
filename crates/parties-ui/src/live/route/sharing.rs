//! What begins a share, and that nothing does where nothing can be shared
//! ([`LiveOptions::unavailable_actions`](super::super::LiveOptions::unavailable_actions)):
//! the window has no button for it there, and a command that comes in another
//! way finds the same.

use super::super::effect::Effect;
use super::super::view::ViewState;
use super::toggle_menu;
use crate::commands::Command;
use crate::model::{SettingsPage, VoiceBlockMenu};

/// Whether `command` begins a share, opens what lists the sources of one, or
/// opens the page that is about nothing else. Without them there is no dialog,
/// menu or page for any other command of a share to act on.
pub(super) const fn leads_to_a_share(command: &Command) -> bool {
    matches!(
        command,
        Command::ToggleStreamMenu
            | Command::ChooseShare(_)
            | Command::ToggleStream(_)
            | Command::ShareActiveWindow
            | Command::ShowSettingsPage(SettingsPage::VideoAndSharing)
    )
}

/// Opens the Stream menu, or closes it.
pub(super) fn toggle_stream_menu(view: &mut ViewState) -> Vec<Effect> {
    toggle_menu(view, VoiceBlockMenu::Stream);
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::super::route;
    use super::*;
    use crate::live::LiveOptions;
    use crate::live::testing::{NOW, data, in_lobby, one_party};
    use crate::model::{HotkeyAction, PartyId, StreamSource, View};

    fn options(unavailable: &'static [HotkeyAction]) -> LiveOptions {
        LiveOptions {
            unavailable_actions: unavailable,
            ..LiveOptions::default()
        }
    }

    /// The window in the voice room of a client that cannot do `unavailable`.
    fn view(unavailable: &'static [HotkeyAction]) -> ViewState {
        let mut view = ViewState::at_start(&one_party().client, &options(unavailable));
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        view
    }

    fn begins() -> [Command; 7] {
        [
            Command::ToggleStreamMenu,
            Command::ChooseShare(StreamSource::Screen),
            Command::ChooseShare(StreamSource::Camera),
            Command::ChooseShare(StreamSource::Music),
            Command::ToggleStream(StreamSource::Screen),
            Command::ShareActiveWindow,
            Command::ShowSettingsPage(SettingsPage::VideoAndSharing),
        ]
    }

    /// Whether `command` changed the window, or asked anything of the engine.
    fn does_something(unavailable: &'static [HotkeyAction], command: Command) -> bool {
        let mut sources = one_party();
        in_lobby(data(&mut sources), Vec::new(), Vec::new());
        let mut view = view(unavailable);
        let before = view.clone();
        let effects = route(&mut view, &sources, command, NOW);
        !effects.is_empty() || view != before
    }

    #[test]
    fn nothing_begins_a_share_where_nothing_can_be_shared() {
        const NOTHING: &[HotkeyAction] = &[
            HotkeyAction::ToggleScreenShare,
            HotkeyAction::ShareActiveWindow,
            HotkeyAction::ToggleCamera,
        ];
        // One of the two is enough to share something.
        const NO_CAMERA: &[HotkeyAction] = &[HotkeyAction::ToggleCamera];
        const NO_SCREEN: &[HotkeyAction] = &[
            HotkeyAction::ToggleScreenShare,
            HotkeyAction::ShareActiveWindow,
        ];
        // What the buttons go by.
        assert!(!options(NOTHING).abilities().shares);
        for some in [&[], NO_CAMERA, NO_SCREEN] {
            assert!(options(some).abilities().shares, "{some:?}");
        }
        for command in begins() {
            let name = format!("{command:?}");
            assert!(!does_something(NOTHING, command.clone()), "{name}");
            for some in [&[], NO_CAMERA, NO_SCREEN] {
                assert!(does_something(some, command.clone()), "{name}: {some:?}");
            }
        }
        // The other pages and menus are there as before.
        let keys = Command::ShowSettingsPage(SettingsPage::Keys);
        assert!(does_something(NOTHING, keys));
        assert!(does_something(NOTHING, Command::TogglePresenceMenu));
    }
}
