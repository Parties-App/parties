//! What the key of push to mute muted.
//!
//! The key lifts the mute it made when it goes up, and nothing else: not a
//! mute somebody has had a hand on since. The user would be on the air
//! although the last thing they pressed was "Mute".

use core::sync::atomic::{AtomicBool, Ordering};

use parties_ui::{Command, ShellModel};

use super::Inner;

/// The claim of the key on the user's mute.
#[derive(Debug, Default)]
pub(super) struct KeyMute {
    /// The key is down, the mute that stands is the one it made, and nobody
    /// else has touched it.
    claims: AtomicBool,
}

impl KeyMute {
    /// The key went down or up. On the window's thread, where every other
    /// press is made too.
    fn key(&self, model: &ShellModel, down: bool) {
        let me = model.me();
        if down {
            if !me.muted {
                model.dispatch(Command::SetMuted(true));
                // Nobody was muted without a party, or under a moderator's
                // mute.
                let me = model.me();
                self.claims
                    .store(me.muted && !me.server_muted, Ordering::Release);
            }
        } else if self.claims.swap(false, Ordering::AcqRel) && me.muted && !me.deafened {
            // Of a deafened user it would turn the sound on as well, and that
            // was not the key that turned it off.
            model.dispatch(Command::SetMuted(false));
        }
    }

    /// Every command before it is carried out. One of the key itself finds no
    /// claim: that is made after the first and ends before the second.
    pub(super) fn sees(&self, command: &Command) {
        if matches!(command, Command::ToggleMute | Command::SetMuted(_)) {
            self.claims.store(false, Ordering::Release);
        }
    }

    /// A turn of the window's core ended: a moderator's mute ends the claim,
    /// also when it is lifted before the key goes up. From any thread.
    pub(super) fn follow(&self, model: Option<&ShellModel>) {
        if self.claims.load(Ordering::Acquire) && model.is_some_and(|model| model.me().server_muted)
        {
            self.claims.store(false, Ordering::Release);
        }
    }
}

impl Inner {
    /// The push-to-mute key went down or up. On the window's thread. A client
    /// that stops reports every key as up, also one that is still down: that
    /// lifts nothing, or the user would be on the air on the way out.
    pub(super) fn push_to_mute(&self, down: bool) {
        if self.stopping.load(Ordering::Acquire) {
            return;
        }
        if let Some(model) = self.model() {
            self.key_mute.key(model, down);
        }
    }
}
