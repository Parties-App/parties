//! The window of a user who set no shortcut: what the Hotkeys page offers
//! then, and where the window says that push to talk opens no microphone.

mod common;

use std::sync::{Arc, Mutex};

use common::Harness;
use parties_ui::{
    Command, ShellModel,
    fixtures::{self, Pictures},
    model::{HotkeyAction, InputMode, KeyChord, KeyName, SettingsPage, ShellState},
};

const NO_KEY: &str = "Push to talk has no key yet, so nobody hears you.";

/// A page of Settings of a user who set no shortcut.
fn unset(page: SettingsPage) -> ShellState {
    fixtures::without_shortcuts(fixtures::glass_settings(&Pictures::none(), page))
}

fn space() -> Option<KeyChord> {
    Some(KeyChord::new([KeyName::Space]))
}

fn tell(shell: &mut Harness, command: Command) {
    shell.model.dispatch(command);
    shell.pass();
}

#[test]
fn nothing_is_set_and_there_is_nothing_to_clear() {
    let mut shell = Harness::with(unset(SettingsPage::Hotkeys));
    for action in HotkeyAction::ALL {
        let slug = action.slug();
        assert_eq!(
            shell.text(&format!("hotkey-{slug}-keys")),
            "Add shortcut",
            "{slug}"
        );
        assert!(!shell.exists(&format!("hotkey-{slug}-unset")), "{slug}");
    }
    assert!(shell.has_class("hotkeys-clear", "inert"));

    // One shortcut is enough for the button, and it takes that one away.
    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::PushToMute, space()),
    );
    assert!(!shell.has_class("hotkeys-clear", "inert"));
    shell.click("hotkeys-clear");
    assert_eq!(shell.text("hotkey-push-to-mute-keys"), "Add shortcut");
    assert!(shell.has_class("hotkeys-clear", "inert"));
}

#[test]
fn a_press_on_the_dimmed_button_asks_for_nothing() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let model = ShellModel::with_handler(
        unset(SettingsPage::Hotkeys),
        Arc::new(move |_, command| log.lock().unwrap().push(command)),
    );
    let mut shell = Harness::on_model(model, false);
    shell.click("hotkeys-clear");
    assert_eq!(*asked.lock().unwrap(), []);
}

#[test]
fn clearing_ends_a_choice_and_a_question() {
    let mut shell = Harness::with(unset(SettingsPage::Hotkeys));
    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::ToggleMute, space()),
    );
    shell.click("hotkey-toggle-deafen");
    assert!(shell.has_class("hotkey-toggle-deafen", "capturing"));
    shell.click("hotkeys-clear");
    assert!(!shell.has_class("hotkey-toggle-deafen", "capturing"));

    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::ToggleMute, space()),
    );
    tell(
        &mut shell,
        Command::HotkeyClash {
            action: HotkeyAction::ToggleDeafen,
            holder: HotkeyAction::ToggleMute,
            keys: KeyChord::new([KeyName::Space]),
        },
    );
    assert!(shell.exists("hotkey-toggle-deafen-clash"));
    shell.click("hotkeys-clear");
    assert!(!shell.exists("hotkey-toggle-deafen-clash"));
}

#[test]
fn shortcuts_are_held_back_only_while_one_is_in_force() {
    let mut shell = Harness::with(unset(SettingsPage::Hotkeys));
    tell(&mut shell, Command::SetHotkeysHeldBack(true));
    assert!(!shell.exists("hotkeys-held-back"), "none is set");
    // The key of push to talk does nothing while voice opens the
    // microphone.
    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::PushToTalk, space()),
    );
    assert!(!shell.exists("hotkeys-held-back"));
    tell(&mut shell, Command::SetInputMode(InputMode::PushToTalk));
    assert!(shell.exists("hotkeys-held-back"));
    shell.click("hotkeys-clear");
    assert!(!shell.exists("hotkeys-held-back"));
}

#[test]
fn push_to_talk_without_a_key_says_so_under_the_choice_of_the_mode() {
    let mut shell = Harness::with(unset(SettingsPage::VoiceAndAudio));
    assert!(!shell.exists("voice-no-talk-key"), "voice opens it");

    shell.click("voice-mode-push-to-talk");
    assert_eq!(shell.text("voice-no-talk-key-text"), NO_KEY);
    let (first_x, mode_y, _, mode_height) = shell.bounds("voice-mode-activity");
    let (last_x, _, last_width, _) = shell.bounds("voice-mode-push-to-talk");
    let (x, y, width, height) = shell.bounds("voice-no-talk-key");
    assert_eq!((x, y), (first_x, mode_y + mode_height + 8.0));
    assert!((x + width - last_x - last_width).abs() < 0.5);
    assert_eq!(height, 38.0, "one line of text");

    // It goes with the mode, and with a key.
    shell.click("voice-mode-activity");
    assert!(!shell.exists("voice-no-talk-key"));
    shell.click("voice-mode-push-to-talk");
    assert!(shell.exists("voice-no-talk-key"));
    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::PushToTalk, space()),
    );
    assert!(!shell.exists("voice-no-talk-key"));
    // Taken away, it is missing again.
    tell(&mut shell, Command::ClearHotkeys);
    assert!(shell.exists("voice-no-talk-key"));
}

#[test]
fn choose_key_opens_the_hotkeys_page_and_waits_for_the_keys() {
    let state = fixtures::push_to_talk_without_a_key(unset(SettingsPage::VoiceAndAudio));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let model = ShellModel::with_handler(
        state.clone(),
        Arc::new(move |_, command| log.lock().unwrap().push(command)),
    );
    Harness::on_model(model, false).click("voice-choose-key");
    // A change of the page ends a capture, so the page comes first.
    assert_eq!(
        *asked.lock().unwrap(),
        [
            Command::ShowSettingsPage(SettingsPage::Hotkeys),
            Command::CaptureHotkey(HotkeyAction::PushToTalk),
        ]
    );

    let mut shell = Harness::with(state);
    shell.click("voice-choose-key");
    assert_eq!(shell.text("settings-title"), "Hotkeys");
    assert!(shell.has_class("hotkey-push-to-talk", "capturing"));
}

#[test]
fn the_voice_block_says_why_nobody_hears_the_user() {
    let room = fixtures::glass_room(&Pictures::none());
    let mut shell = Harness::with(fixtures::push_to_talk_without_a_key(room));
    assert_eq!(shell.text("no-talk-key"), NO_KEY);

    // Somebody who turned their microphone off knows why.
    tell(&mut shell, Command::ToggleMute);
    assert!(!shell.exists("no-talk-key"));
    tell(&mut shell, Command::ToggleMute);
    assert!(shell.exists("no-talk-key"));
    // By voice, and with a key, they are heard.
    tell(&mut shell, Command::SetInputMode(InputMode::VoiceActivity));
    assert!(!shell.exists("no-talk-key"));
    tell(&mut shell, Command::SetInputMode(InputMode::PushToTalk));
    assert!(shell.exists("no-talk-key"));
    tell(
        &mut shell,
        Command::SetHotkey(HotkeyAction::PushToTalk, space()),
    );
    assert!(!shell.exists("no-talk-key"));

    // A moderator who muted them is the reason that counts, and outside a
    // room there is nobody to hear them.
    tell(&mut shell, Command::ClearHotkeys);
    let mut muted = shell.model.snapshot();
    muted.me.server_muted = true;
    shell.model.apply(muted);
    shell.pass();
    assert!(shell.exists("held-by-moderator") && !shell.exists("no-talk-key"));
    let mut outside = shell.model.snapshot();
    outside.me.server_muted = false;
    outside.me.room = None;
    shell.model.apply(outside);
    shell.pass();
    assert!(!shell.exists("no-talk-key"));
}
