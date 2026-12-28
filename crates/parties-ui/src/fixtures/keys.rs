//! The keys of the user, and the dialogs about keys, one state each.

use super::{Pictures, glass_home, glass_settings, glass_shell};
use crate::{
    model::{
        HardwareKeyName, KeyAsker, KeyDialog, KeyEntry, KeyFault, KeyKind, KeyLinkState, KeyOffer,
        KeyPin, KeyProblem, KeyRequest, KeyStep, KeyTask, KeyTouch, KeyWait, Keys, MissingKey,
        PartyLinkLine, PinAsked, SettingsPage, ShellState, TouchPhase, WaitInstead, WaitSign,
    },
    msg,
};

/// "Your keys", as the Keys page of the Glass window draws them.
pub(super) fn user_keys() -> Keys {
    Keys {
        keys: vec![
            KeyEntry {
                id: 1,
                kind: KeyKind::Passkey,
                name: "Passkey \u{b7} Windows Hello".to_owned(),
                detail: "Added 11 Nov 2026 \u{b7} last used today".to_owned(),
                missing: None,
            },
            KeyEntry {
                id: 2,
                kind: KeyKind::Passkey,
                name: "Passkey \u{b7} iCloud Keychain".to_owned(),
                detail: "Added 11 Nov 2026 on iPhone 17 Pro \u{b7} linked to 3 of 4 parties"
                    .to_owned(),
                missing: None,
            },
            KeyEntry {
                id: 3,
                kind: KeyKind::HardwareKey,
                name: "YubiKey 5C NFC".to_owned(),
                detail: "Added 2 Nov 2026 \u{b7} last used yesterday".to_owned(),
                missing: None,
            },
        ],
        offer: KeyOffer::ALL,
        removing: Vec::new(),
    }
}

/// The parties a new passkey is linked to, as its frame draws them.
pub(crate) fn passkey_links() -> Vec<PartyLinkLine> {
    [
        ("Night Shift", KeyLinkState::Linked),
        ("Cinema Sunday", KeyLinkState::Linked),
        ("Basement LAN", KeyLinkState::Linking),
        ("Old Guild", KeyLinkState::Later),
    ]
    .into_iter()
    .map(|(party, state)| PartyLinkLine {
        party: party.to_owned(),
        state,
    })
    .collect()
}

/// The passkey being asked for, as its frame draws it.
fn passkey_wait() -> KeyWait {
    KeyWait {
        kind: KeyKind::Passkey,
        sign: WaitSign::Finger,
        title: msg::key_wait_unlock_passkey().to_owned(),
        line: "Windows Hello is asking for your face, fingerprint or PIN".to_owned(),
        refused: false,
        note: "Needed once on this computer".to_owned(),
        instead: Some(WaitInstead::AnotherKey),
    }
}

/// The hardware key being asked for a touch, as its frame draws it.
pub(crate) fn hardware_key_wait() -> KeyWait {
    KeyWait {
        kind: KeyKind::HardwareKey,
        sign: WaitSign::Key,
        title: msg::key_wait_touch().to_owned(),
        line: "YubiKey 5C NFC is blinking".to_owned(),
        refused: false,
        note: "Signing in to Night Shift".to_owned(),
        instead: None,
    }
}

/// The names [`glass_key_dialog`] knows: the dialogs the design of the
/// Glass window draws, and after them those of a security key this window
/// asks itself (`docs/design/specs/hardware-key-on-mac.md`).
pub const KEY_DIALOGS: [&str; 20] = [
    "unlock",
    "intro",
    "linked",
    "problem",
    "touch",
    "pin",
    "name",
    "no-key",
    "plug-in",
    "taken-out",
    "choose",
    "first-pin",
    "wrong-pin",
    "last-pin",
    "set-pin",
    "replug",
    "locked",
    "finger",
    "finger-refused",
    "touch-again",
];

/// One of the dialogs about keys over Home, by its name in
/// [`KEY_DIALOGS`]. `None` for another name.
pub fn glass_key_dialog(pictures: &Pictures, name: &str) -> Option<ShellState> {
    let step = |step| KeyDialog::of_step(KeyKind::HardwareKey, KeyTask::Unlock, step, 1);
    let pin = |why, attempts_left| step(KeyStep::Pin { why, attempts_left });
    let dialog = match name {
        "unlock" => KeyDialog::Waiting(passkey_wait()),
        "intro" => KeyDialog::PasskeyIntro,
        "linked" => KeyDialog::PasskeyLinked(passkey_links()),
        "problem" => KeyDialog::Problem(KeyProblem::PASSKEY_UNSUPPORTED),
        "touch" => KeyDialog::Waiting(hardware_key_wait()),
        "pin" => KeyDialog::Pin(KeyPin::new(PinAsked::First, 3, 1)),
        "name" => KeyDialog::NameHardwareKey(HardwareKeyName {
            name: "YubiKey 5C NFC".to_owned(),
        }),
        "no-key" => KeyDialog::Problem(KeyProblem::NO_HARDWARE_KEY),
        "plug-in" => step(KeyStep::PlugIn { taken_out: false }),
        "taken-out" => step(KeyStep::PlugIn { taken_out: true }),
        "choose" => step(KeyStep::Choose { keys: 2 }),
        "first-pin" => pin(PinAsked::First, 8),
        "wrong-pin" => pin(PinAsked::Wrong, 6),
        "last-pin" => pin(PinAsked::Wrong, 1),
        "set-pin" => step(KeyStep::NewPin {
            least: 4,
            refused: false,
        }),
        "replug" => step(KeyStep::Replug { attempts_left: 5 }),
        "locked" => KeyDialog::Problem(
            KeyProblem::new(KeyFault::PinBlocked, KeyKind::HardwareKey, KeyTask::Unlock)
                .asked_by(KeyAsker::Window),
        ),
        "finger" => step(KeyStep::Finger { refused: None }),
        "finger-refused" => step(KeyStep::Finger { refused: Some(2) }),
        "touch-again" => step(KeyStep::Touch { second: true }),
        _ => return None,
    };
    let mut state = glass_home(pictures);
    state.key_dialog = Some(dialog);
    Some(state)
}

/// The names [`glass_key_request`] and [`glass_key_missing`] know: the states
/// of a hardware key that a party lacks
/// (`docs/design/specs/hardware-key-touch.md`).
pub const KEY_REQUESTS: [&str; 8] = [
    "one", "more", "two-keys", "windows", "asking", "answered", "failed", "waits",
];

/// The touch of the key in a state of [`KEY_REQUESTS`].
fn touch_of(name: &str) -> Option<KeyTouch> {
    let phase = match name {
        "one" | "more" | "two-keys" | "failed" => TouchPhase::Ready,
        "windows" => TouchPhase::Asked(KeyAsker::System),
        "asking" => TouchPhase::Asked(KeyAsker::Window),
        "answered" => TouchPhase::Answered(KeyAsker::System),
        "waits" => TouchPhase::Waits,
        _ => return None,
    };
    Some(KeyTouch {
        phase,
        failed: name == "failed",
    })
}

/// The party with the card that asks for the touch of a key it lacks, by the
/// name of its state in [`KEY_REQUESTS`]. `None` for another name.
pub fn glass_key_request(pictures: &Pictures, name: &str) -> Option<ShellState> {
    let touch = touch_of(name)?;
    let more: &[&str] = match name {
        "more" | "two-keys" => &["Raiders", "Attic"],
        _ => &[],
    };
    let mut state = glass_shell(pictures);
    state.key_request = Some(KeyRequest {
        key: 3,
        name: "YubiKey 5C NFC".to_owned(),
        party: state.party.name.clone(),
        more: more.iter().map(|name| (*name).to_owned()).collect(),
        several_keys: name == "two-keys",
        touch,
    });
    Some(state)
}

/// The Keys page while a party lacks the hardware key, in the same states.
pub fn glass_key_missing(pictures: &Pictures, name: &str) -> Option<ShellState> {
    let touch = touch_of(name)?;
    let mut state = glass_settings(pictures, SettingsPage::Keys);
    state.keys.keys.last_mut()?.missing = Some(MissingKey {
        connected: vec!["Night Shift".to_owned()],
        offline: if name == "more" {
            vec!["Raiders".to_owned()]
        } else {
            Vec::new()
        },
        touch,
    });
    Some(state)
}
