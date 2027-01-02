//! What the shell tells the user of what happened in the engine: by a
//! sound, and through the system.

use std::sync::Arc;

use parties_core::PageSound;
use parties_shell::facts::{self, Happening, NotifyFor, SoundFor};
use parties_ui::live::PlaysSound;
use parties_ui::live::effect::ChatKey;

use super::Inner;

/// Plays what the page of a plugin asks for.
pub(super) fn plays(inner: &Arc<Inner>) -> PlaysSound {
    // Weak: the live core holds this, and the shell holds the live core.
    let inner = Arc::downgrade(inner);
    Arc::new(move |sound: PageSound| {
        if let Some(inner) = inner.upgrade() {
            inner.plays(sound);
        }
    })
}

impl Inner {
    /// The chat the user looks at, if any: the one in the middle of the
    /// window, while the window is the one in front.
    pub(super) fn chat_looked_at(&self) -> Option<ChatKey> {
        if self.window.is_in_front() {
            self.core()?.chat_on_show()
        } else {
            None
        }
    }

    /// Plays a sound of a plugin, as the settings are now, while its page is
    /// there.
    fn plays(&self, sound: PageSound) {
        let app = self.model().map(|model| model.app());
        if let Some(volume) = app.and_then(|app| facts::plugin_sound_volume(&app)) {
            let heard = sound.sound.clone();
            let wanted = Box::new(move || sound.is_wanted());
            self.cues.play_plugin(heard, volume, wanted);
        }
    }

    /// Plays the sounds of what happened, and has the system show its
    /// notifications.
    pub(super) fn happened(&self, happenings: &[Happening]) {
        if happenings.is_empty() {
            return;
        }
        // The settings as the window holds them now: a switch, the volume
        // slider or "Do not disturb" counts from the next event on.
        let Some(app) = self.model().map(|model| model.app()) else {
            return;
        };
        let volume = facts::cue_volume(app.sounds, app.sound_volume);
        let (heard, shown) = (SoundFor::from(&app), NotifyFor::from(&app));
        let in_front = self.window.is_in_front();
        for happening in happenings {
            if let (Some(volume), Some(cue)) = (volume, facts::cue(happening, heard)) {
                self.cues.play(cue, volume);
            }
            if let Some(notification) = facts::notification(happening, shown, in_front)
                && let Err(error) = self.notifier.notify(&notification)
            {
                tracing::warn!(%error, "a notification could not be shown");
            }
        }
    }
}
