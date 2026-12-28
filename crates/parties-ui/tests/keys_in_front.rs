//! The window of a client whose keys are heard only while it is in front, and
//! whose user can change nothing about that: a desktop on Linux that passes the
//! keys on to the window in front alone.

mod common;

use std::sync::{Arc, Mutex};

use common::Harness;
use parties_ui::{
    Command, ShellModel,
    fixtures::{
        self, Pictures,
        hotkeys::{on_linux, push_to_talk_on_linux},
    },
    model::{HotkeyAction, InputMode, KeyReader, SettingsPage, ShellState},
};

const IN_FRONT: KeyReader = KeyReader::InFrontForGood;
const PAGE: &str = "Shortcuts work while Parties is in front. In other apps and games they often do \
                    not, because your system does not pass the keys on.";
const WITH_A_KEY: &str =
    "In other apps and games your key often does not work, and nobody hears you.";
const WITHOUT: &str = "Push to talk has no key yet, so nobody hears you. In other apps and games a \
                       key often does not work.";

fn page(page: SettingsPage) -> ShellState {
    fixtures::glass_settings(&Pictures::none(), page)
}

/// A window that writes down what it is asked for and does none of it.
fn listening(state: ShellState) -> (Harness, Arc<Mutex<Vec<Command>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let model = ShellModel::with_handler(
        state,
        Arc::new(move |_, command| log.lock().unwrap().push(command)),
    );
    (Harness::on_model(model, false), asked)
}

#[test]
fn the_page_says_so_first_and_always_and_its_fields_work() {
    let mut shell = Harness::with(on_linux(page(SettingsPage::Hotkeys), IN_FRONT));
    let clear_and_look = |shell: &mut Harness| {
        shell.click("hotkeys-clear");
        assert_eq!(shell.text("hotkeys-held-back-text"), PAGE);
    };
    assert_eq!(shell.text("hotkeys-held-back-text"), PAGE);
    assert!(!shell.exists("hotkeys-allow"), "there is nothing to allow");
    let (x, y, width, height) = shell.bounds("hotkeys-held-back");
    assert_eq!((x, width, height), (316.0, 1084.0, 38.0));
    let (text, _, text_width, _) = shell.bounds("hotkeys-held-back-text");
    assert_eq!(text + text_width, x + width - 12.0);
    let (_, first, ..) = shell.bounds("hotkey-push-to-talk");
    assert_eq!(first, y + height + 10.0);

    // A field takes a shortcut as anywhere.
    shell.click("hotkey-toggle-deafen");
    assert!(shell.has_class("hotkey-toggle-deafen", "capturing"));
    clear_and_look(&mut shell);

    shell.tree.resize(1020, 640);
    shell.pass();
    shell.pass();
    assert_eq!(shell.bounds("hotkeys-held-back").3, 42.0, "two lines");
}

#[test]
fn where_the_keys_are_read_everywhere_nothing_is_said() {
    let mut shell = Harness::with(on_linux(page(SettingsPage::Hotkeys), KeyReader::Everywhere));
    assert!(!shell.exists("hotkeys-held-back"));
}

#[test]
fn what_the_client_cannot_do_has_no_row() {
    let mut shell = Harness::with(on_linux(page(SettingsPage::Hotkeys), KeyReader::Everywhere));
    let shown: Vec<bool> = HotkeyAction::ALL
        .map(|action| shell.exists(&format!("hotkey-{}", action.slug())))
        .to_vec();
    assert_eq!(
        shown,
        [true, true, true, false, false, false, true, true],
        "neither the screen, nor a window, nor a camera"
    );
}

#[test]
fn push_to_talk_is_offered_and_its_notice_leads_to_the_other_mode() {
    let voice = || page(SettingsPage::VoiceAndAudio);
    for (has_key, said) in [(true, WITH_A_KEY), (false, WITHOUT)] {
        let state = push_to_talk_on_linux(voice(), IN_FRONT, has_key);
        let (mut shell, asked) = listening(state.clone());
        assert_eq!(shell.text("voice-no-talk-key-text"), said);
        assert!(!shell.exists("voice-choose-key"));
        assert!(!shell.has_class("voice-mode-push-to-talk", "inert"));
        shell.click("voice-use-activity");
        assert_eq!(
            *asked.lock().unwrap(),
            [Command::SetInputMode(InputMode::VoiceActivity)]
        );

        // A key takes the keyboard to the card that is chosen now.
        let mut shell = Harness::with(state);
        while shell.focused().as_deref() != Some("voice-use-activity") {
            shell.key("Tab");
        }
        shell.key("Enter");
        assert!(!shell.exists("voice-no-talk-key"));
        assert_eq!(shell.focused().as_deref(), Some("voice-mode-activity"));
        assert!(shell.ringed());

        // It can be chosen again, and is told again.
        shell.click("voice-mode-push-to-talk");
        assert_eq!(shell.text("voice-no-talk-key-text"), said);
    }
    // By voice there is nothing to tell.
    let mut shell = Harness::with(on_linux(voice(), IN_FRONT));
    assert!(!shell.exists("voice-no-talk-key"));
}

#[test]
fn the_voice_block_speaks_only_of_a_key_that_is_missing() {
    let room = || fixtures::glass_room(&Pictures::none());
    let mut shell = Harness::with(push_to_talk_on_linux(room(), IN_FRONT, true));
    assert!(!shell.exists("no-talk-key"), "in front the key works");
    let mut shell = Harness::with(push_to_talk_on_linux(room(), IN_FRONT, false));
    assert_eq!(
        shell.text("no-talk-key"),
        "Push to talk has no key yet, so nobody hears you."
    );
}
