//! The keys of the user: what the pages show of them, and the presses of the
//! buttons that ask for a key.

use lurq::app::events::MouseEvent;

use super::ShellModel;
use crate::commands::Command;
use crate::model::{Hotkeys, KeyRequest, Keys};

impl ShellModel {
    /// What the Keys page shows.
    pub fn keys(&self) -> Keys {
        self.inner.signals.keys.get()
    }

    /// The card that asks for the touch of a key the party in view lacks.
    pub fn key_request(&self) -> Option<KeyRequest> {
        self.inner.signals.key_request.get()
    }

    /// What the Hotkeys page shows.
    pub fn hotkeys(&self) -> Hotkeys {
        self.inner.signals.hotkeys.get()
    }

    /// The answer to a press of a button that becomes another one where it was
    /// pressed: [`Self::command`], and a key that is held down presses it
    /// once, however often the system repeats it.
    pub(crate) fn command_once(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        move |event: MouseEvent| {
            model.spend_key(&event);
            model.command(command.clone())(event);
        }
    }
}
