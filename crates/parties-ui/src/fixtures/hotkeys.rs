//! The shortcuts on fixture data: of a user who chose them, of one who did
//! not, and in a client that reads no keys.

use crate::model::{
    HotkeyAction, Hotkeys, InputMode, KeyChord, KeyName, KeyReader, ShellState, Unread,
};

/// The shortcuts as the Hotkeys frame draws them: chosen for all but two,
/// with the mute shortcut taken by another application and a capture
/// running for the camera.
pub(super) fn glass() -> Hotkeys {
    let mut hotkeys = Hotkeys::none();
    let button = KeyChord::new([KeyName::Mouse(4)]);
    hotkeys.set(HotkeyAction::PushToTalk, Some(button));
    for (action, key) in [
        (HotkeyAction::ToggleMute, KeyName::Printed('M')),
        (HotkeyAction::ToggleDeafen, KeyName::Printed('D')),
        (HotkeyAction::ToggleScreenShare, KeyName::Printed('S')),
        (HotkeyAction::ShareActiveWindow, KeyName::Printed('E')),
        (HotkeyAction::DiagnosticsOverlay, KeyName::Function(3)),
    ] {
        let keys = KeyChord::new([KeyName::Ctrl, KeyName::Shift, key]);
        hotkeys.set(action, Some(keys));
    }
    for shortcut in &mut hotkeys.shortcuts {
        shortcut.conflict = shortcut.action == HotkeyAction::ToggleMute;
    }
    hotkeys.capturing = Some(HotkeyAction::ToggleCamera);
    hotkeys
}

/// The page waits for the keys of `action`. Where nobody reads them the shell
/// ends that at once.
pub(super) fn capture(hotkeys: &mut Hotkeys, action: HotkeyAction) {
    hotkeys.capturing = hotkeys.unread().is_none().then_some(action);
    hotkeys.clash = None;
}

/// `state` in a client that reads no keys, for the reason `why`. The shortcuts
/// that were chosen before are kept.
pub fn with_keys_unread(mut state: ShellState, why: Unread) -> ShellState {
    state.hotkeys.reader = KeyReader::Nobody(why);
    state.hotkeys.capturing = None;
    state
}

/// The same of a user who chose push to talk in an earlier run.
pub fn push_to_talk_unread(state: ShellState, why: Unread) -> ShellState {
    let mut state = with_keys_unread(state, why);
    state.voice.input_mode = InputMode::PushToTalk;
    state
}

/// `state` of a user who set no shortcut, as in a new installation.
pub fn without_shortcuts(mut state: ShellState) -> ShellState {
    state.hotkeys = Hotkeys::none();
    state
}

/// The same user with push to talk as the input mode: nothing opens their
/// microphone.
pub fn push_to_talk_without_a_key(state: ShellState) -> ShellState {
    let mut state = without_shortcuts(state);
    state.voice.input_mode = InputMode::PushToTalk;
    state
}
