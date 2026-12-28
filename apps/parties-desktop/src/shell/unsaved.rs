//! The shortcuts that wait to be written to the client database.
//!
//! The runtime keeps no order between two tasks, so a write does not carry
//! what it is to write. It takes that when it holds the store, and is the only
//! one that waits: of two writes the second has the newer shortcuts, and a
//! change that is overtaken is not written at all.

use std::sync::{Arc, Mutex};

use parties_store::settings::HotkeySettings;
use parties_store::{Store, StoreError};

use super::{Inner, lock};
use crate::l10n::msg;

/// The shortcuts as they were last changed, until a write takes them.
#[derive(Debug, Default)]
pub(super) struct UnsavedShortcuts(Mutex<Option<HotkeySettings>>);

impl UnsavedShortcuts {
    /// `shortcuts` are to be written. Returns whether the caller is to start a
    /// write: one that has not taken anything yet will take these.
    fn changed(&self, shortcuts: HotkeySettings) -> bool {
        lock(&self.0).replace(shortcuts).is_none()
    }

    /// Writes what waits. A write that fails does not wait again: the next
    /// change brings all the shortcuts with it.
    fn write_into(&self, store: &mut Store) -> Result<(), StoreError> {
        let waiting = lock(&self.0).take();
        waiting.map_or(Ok(()), |shortcuts| store.set_hotkey_settings(&shortcuts))
    }
}

impl Inner {
    /// Writes the shortcuts as they are now, and tells the user if that fails.
    /// Does not wait for it. The client that stops does: the write holds the
    /// core.
    pub(super) fn save_shortcuts(self: &Arc<Self>) {
        let Some(core) = self.core() else { return };
        let begins = {
            // Held for both steps: the newest shortcuts are the last to wait.
            let shortcuts = lock(&self.shortcuts);
            self.unsaved_shortcuts.changed(shortcuts.settings.clone())
        };
        if !begins {
            return;
        }
        let inner = Arc::clone(self);
        self.runtime.spawn(async move {
            let writer = Arc::clone(&inner);
            let saved = core
                .with_store(move |store| writer.unsaved_shortcuts.write_into(store))
                .await;
            if let Some(Err(error)) = saved {
                tracing::warn!(%error, "the shortcuts could not be saved");
                inner.notice(true, msg::shortcuts_not_saved());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use parties_store::settings::{Chord, HotkeyAction, Key, Modifiers};

    use super::*;

    fn mute_on(code: u32) -> HotkeySettings {
        let chord = Chord::new(Modifiers::ALT, &[Key::Code(code)]).expect("a chord");
        let mut shortcuts = HotkeySettings::default();
        shortcuts.set(HotkeyAction::ToggleMute, Some(chord));
        shortcuts
    }

    #[test]
    fn one_write_waits_at_most_and_takes_the_newest() {
        let data = tempfile::tempdir().expect("a directory");
        let mut store = Store::open(data.path().join("client.db")).expect("a database");
        let unsaved = UnsavedShortcuts::default();
        assert!(unsaved.changed(mute_on(0x41)));
        assert!(!unsaved.changed(mute_on(0x42)), "a write waits already");
        unsaved.write_into(&mut store).expect("written");
        assert_eq!(store.hotkey_settings().expect("readable"), mute_on(0x42));

        // That write took what there was: the next change needs its own.
        assert!(unsaved.changed(mute_on(0x43)));
        unsaved.write_into(&mut store).expect("written");
        assert_eq!(store.hotkey_settings().expect("readable"), mute_on(0x43));
    }
}
