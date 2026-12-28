//! The keys of the fixture's identity. A fixture has no system to ask and
//! no key to touch: each dialog goes on at once, as if they had answered.

use super::super::keys::{hardware_key_wait, passkey_links};
use super::FixtureCore;
use crate::{
    commands::Command,
    model::{
        HardwareKeyName, KeyAsker, KeyDialog, KeyEntry, KeyKind, KeyPin, KeyProblem, KeyReply,
        KeyTouch, PinAsked, ShellState, TouchPhase, TypedPin,
    },
};

/// The PIN the fixture's hardware key refuses.
pub const WRONG_PIN: &str = "000000";

impl FixtureCore {
    /// [`FixtureCore::handle`], with what was in the fields for a PIN as
    /// the user went on.
    pub(crate) fn handle_with_pin(
        &mut self,
        state: &mut ShellState,
        command: Command,
        typed: Option<TypedPin>,
    ) {
        match typed {
            Some(typed) => answer_key(state, typed),
            None => self.handle(state, command),
        }
    }
}

/// Gives the key the PIN that was typed: it takes every one but
/// [`WRONG_PIN`].
fn answer_key(state: &mut ShellState, typed: TypedPin) {
    let Some(dialog) = &mut state.key_dialog else {
        return;
    };
    let Some(reply) = dialog.answer(typed) else {
        return;
    };
    state.key_dialog = match (&*dialog, reply) {
        (KeyDialog::Pin(pin), KeyReply::Pin(typed)) if typed.expose() == WRONG_PIN => {
            let left = pin.attempts_left.saturating_sub(1);
            Some(KeyDialog::Pin(KeyPin::new(
                PinAsked::Wrong,
                left,
                pin.opening.wrapping_add(1),
            )))
        }
        _ => None,
    };
}

fn add_key(state: &mut ShellState, kind: KeyKind, name: &str) {
    let id = state.keys.keys.iter().map(|key| key.id).max().unwrap_or(0) + 1;
    state.keys.keys.push(KeyEntry {
        id,
        kind,
        name: name.to_owned(),
        detail: "Added just now".to_owned(),
        missing: None,
    });
}

/// Carries out a command about the keys.
pub(super) fn apply(state: &mut ShellState, command: &Command) {
    match command {
        Command::AddPasskey => state.key_dialog = Some(KeyDialog::PasskeyIntro),
        // A fixture has no key to insert and touch: the dialog opens on its
        // last step, with the name the key reports.
        Command::AddHardwareKey => {
            state.key_dialog = Some(KeyDialog::NameHardwareKey(HardwareKeyName {
                name: "YubiKey 5C NFC".to_owned(),
            }));
        }
        // And none to touch: it is asked for until that is cancelled.
        Command::LinkKey(key) => {
            touch_is(state, Some(*key), TouchPhase::Asked(KeyAsker::System));
        }
        Command::PutOffKeyLink => state.key_request = None,
        Command::KeyDialogAccept => key_dialog_accept(state),
        // Another key, this device, the recovery phrase: each is a flow of
        // its own that starts where this dialog ends.
        Command::KeyDialogAlternative => state.key_dialog = None,
        Command::KeyDialogCancel => {
            state.key_dialog = None;
            touch_is(state, None, TouchPhase::Ready);
        }
        Command::SetPinShown(shown) => {
            if let Some(dialog) = &mut state.key_dialog {
                dialog.show_pin(*shown);
            }
        }
        _ => {}
    }
}

/// The touch of `key`, or of every one, is at `phase`: on the card and in the
/// row.
fn touch_is(state: &mut ShellState, key: Option<u32>, phase: TouchPhase) {
    let is_meant = |id: u32| key.is_none_or(|key| key == id);
    let card = state.key_request.as_mut();
    let card = card.filter(|card| is_meant(card.key));
    let rows = state
        .keys
        .keys
        .iter_mut()
        .filter(|entry| is_meant(entry.id));
    let rows = rows.filter_map(|entry| entry.missing.as_mut());
    let touches = card.map(|card| &mut card.touch);
    for touch in touches.into_iter().chain(rows.map(|row| &mut row.touch)) {
        *touch = KeyTouch { phase, ..*touch };
    }
}

/// Goes on from the dialog about a key, as the system and the key would
/// answer: a fixture has neither.
fn key_dialog_accept(state: &mut ShellState) {
    let Some(dialog) = state.key_dialog.take() else {
        return;
    };
    state.key_dialog = match dialog {
        // The system or the key answers a wait, not a button; and without
        // a PIN there is nothing to give the key.
        stays @ (KeyDialog::Waiting(_)
        | KeyDialog::Replug(_)
        | KeyDialog::Pin(_)
        | KeyDialog::SetPin(_)) => Some(stays),
        KeyDialog::PasskeyIntro => {
            add_key(state, KeyKind::Passkey, "Passkey \u{b7} Windows Hello");
            Some(KeyDialog::PasskeyLinked(passkey_links()))
        }
        KeyDialog::PasskeyLinked(_) | KeyDialog::RecoveryPhrase(_) => None,
        KeyDialog::NameHardwareKey(name) => {
            let trimmed = name.name.trim().to_owned();
            if trimmed.is_empty() {
                Some(KeyDialog::NameHardwareKey(name))
            } else {
                add_key(state, KeyKind::HardwareKey, &trimmed);
                None
            }
        }
        // "Try again" starts over where the problem came up.
        KeyDialog::Problem(KeyProblem::PASSKEY_UNSUPPORTED) => Some(KeyDialog::PasskeyIntro),
        KeyDialog::Problem(KeyProblem::NO_HARDWARE_KEY) => {
            Some(KeyDialog::Waiting(hardware_key_wait()))
        }
        // The fixtures show those two problems only.
        KeyDialog::Problem(_) => None,
    };
}
