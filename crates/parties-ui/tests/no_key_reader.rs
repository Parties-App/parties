//! The window of a client that reads no keys: because it has no code for it
//! on this system, or because it was started with `--no-hotkeys`. The pages
//! say so, offer nothing that would do nothing, and leave what was chosen in
//! an earlier run as it is.

mod common;

use std::sync::{Arc, Mutex};

use common::{Harness, audit::nodes};
use lurq::app::events::MouseButton;
use parties_ui::{
    Command, ShellModel,
    fixtures::{
        self, Pictures,
        hotkeys::{push_to_talk_unread, with_keys_unread},
    },
    model::{HotkeyAction, InputMode, KeyChord, KeyName, SettingsPage, ShellState, Unread, View},
};

const REASONS: [Unread; 2] = [Unread::NotOnThisSystem, Unread::OffForThisRun];

const NOT_HERE: &str = "Shortcuts do not work on your system yet. Until they do, use the buttons \
                        in the window, and let your voice open the microphone.";
const OFF: &str = "Shortcuts are off for this run, because Parties was started with \
                   --no-hotkeys. The keys you have chosen are kept.";

/// What a user is told whose microphone never opens.
const fn nobody_hears(why: Unread) -> &'static str {
    match why {
        Unread::NotOnThisSystem => {
            "Push to talk does not work on your system yet, so nobody hears you."
        }
        Unread::OffForThisRun => "Push to talk is off for this run, so nobody hears you.",
    }
}

type Asked = Arc<Mutex<Vec<Command>>>;

/// A window that writes down what it is asked for and does none of it.
fn listening(state: ShellState) -> (Harness, Asked) {
    let asked = Asked::default();
    let log = Arc::clone(&asked);
    let model = ShellModel::with_handler(
        state,
        Arc::new(move |_, command| log.lock().unwrap().push(command)),
    );
    (Harness::on_model(model, false), asked)
}

fn page(page: SettingsPage) -> ShellState {
    fixtures::glass_settings(&Pictures::none(), page)
}

/// The Voice and audio page of a user whose mode is `mode`.
fn voice_page(mode: InputMode, why: Unread) -> ShellState {
    let mut state = with_keys_unread(page(SettingsPage::VoiceAndAudio), why);
    state.voice.input_mode = mode;
    state
}

/// Everything the keyboard stops on as `keys` go round, until it has gone
/// round twice.
fn stops(shell: &mut Harness, keys: &[&str]) -> Vec<String> {
    let mut stops = Vec::new();
    for _ in 0..60 {
        for key in keys {
            shell.key(key);
            stops.extend(shell.focused());
        }
    }
    stops
}

#[test]
fn the_page_of_the_shortcuts_is_one_sentence() {
    for (why, said) in [
        (Unread::NotOnThisSystem, NOT_HERE),
        (Unread::OffForThisRun, OFF),
    ] {
        let mut shell = Harness::with(with_keys_unread(page(SettingsPage::Hotkeys), why));
        assert_eq!(shell.text("hotkeys-not-read"), said);
        assert_eq!(shell.bounds("settings-shortcuts").3, 112.0, "one line");
        let shortcuts: Vec<String> = nodes(&shell.tree)
            .into_iter()
            .filter_map(|node| node.id)
            .filter(|id| id.starts_with("hotkey-") || id == "hotkeys-clear")
            .collect();
        assert!(shortcuts.is_empty(), "{shortcuts:?}");
        // The line under the title asks for no click.
        let asks = nodes(&shell.tree)
            .into_iter()
            .filter_map(|node| node.text)
            .any(|text| text.contains("Click one"));
        assert!(!asks);

        // There is nothing on the page to press.
        let (left, top, width, height) = shell.bounds("settings-page");
        let stopped = stops(&mut shell, &["Tab"]);
        assert!(
            stopped.contains(&"settings-hotkeys".to_owned()),
            "{stopped:?}"
        );
        for id in stopped {
            let (x, y, ..) = shell.bounds(&id);
            let in_page = (left..left + width).contains(&x) && (top..top + height).contains(&y);
            assert!(!in_page, "{id}");
        }

        shell.tree.resize(1020, 640);
        shell.pass();
        shell.pass();
        assert_eq!(shell.bounds("settings-shortcuts").3, 129.0, "two lines");
        // The keys that were chosen are kept.
        let kept = fixtures::glass_shell(&Pictures::none()).hotkeys.shortcuts;
        assert_eq!(shell.model.snapshot().hotkeys.shortcuts, kept);
    }
}

#[test]
fn push_to_talk_says_why_and_takes_no_press() {
    for (why, said) in [
        (Unread::NotOnThisSystem, "Not available on your system yet."),
        (Unread::OffForThisRun, "Off for this run."),
    ] {
        for mode in InputMode::ALL {
            let (mut shell, asked) = listening(voice_page(mode, why));
            let card = "voice-mode-push-to-talk";
            assert!(shell.has_class(card, "inert"));
            assert_eq!(
                shell.has_class(card, "current"),
                mode == InputMode::PushToTalk
            );
            let lines: Vec<String> = nodes(&shell.tree)
                .into_iter()
                .filter_map(|node| node.text)
                .collect();
            assert!(lines.iter().any(|line| line == said), "{lines:?}");
            assert!(!lines.iter().any(|line| line.contains("while you hold")));

            shell.click(card);
            assert_eq!(shell.focused(), None);
            shell.key("Enter");
            assert_eq!(*asked.lock().unwrap(), [], "{why:?} {mode:?}");

            // Tab goes to the one card there is to choose, and the arrows
            // stay on it.
            let (activity, before) = ("voice-mode-activity".to_owned(), card.to_owned());
            let tabbed = stops(&mut shell, &["Tab"]);
            assert!(
                tabbed.contains(&activity) && !tabbed.contains(&before),
                "{tabbed:?}"
            );
            while shell.focused().as_ref() != Some(&activity) {
                shell.key("Tab");
            }
            for key in ["ArrowRight", "ArrowDown", "End", "ArrowLeft", "Home"] {
                shell.key(key);
                assert_eq!(shell.focused().as_ref(), Some(&activity), "{key}");
            }
            assert_eq!(*asked.lock().unwrap(), []);
        }
    }
}

#[test]
fn a_mode_that_opens_no_microphone_is_told_and_left_with_one_button() {
    for why in REASONS {
        // Whether push to talk has a key or not.
        let with_a_key = push_to_talk_unread(page(SettingsPage::VoiceAndAudio), why);
        let mut without = with_a_key.clone();
        without.hotkeys.set(HotkeyAction::PushToTalk, None);
        for state in [with_a_key, without] {
            let (mut shell, asked) = listening(state.clone());
            assert_eq!(shell.text("voice-no-talk-key-text"), nobody_hears(why));
            assert!(!shell.exists("voice-choose-key"));
            // One line of text or two, as wide as the two cards.
            let height = shell.bounds("voice-no-talk-key").3;
            assert_eq!(
                height,
                if why == Unread::OffForThisRun {
                    38.0
                } else {
                    42.0
                }
            );
            // Nobody was asked for another mode before the press.
            assert_eq!(*asked.lock().unwrap(), []);
            shell.click("voice-use-activity");
            assert_eq!(
                *asked.lock().unwrap(),
                [Command::SetInputMode(InputMode::VoiceActivity)]
            );

            // The mouse leaves the keyboard nowhere.
            let mut shell = Harness::with(state.clone());
            shell.click("voice-use-activity");
            assert!(!shell.exists("voice-no-talk-key"));
            assert_eq!(shell.focused(), None);

            // A key takes it to the card that is chosen now.
            let mut shell = Harness::with(state);
            while shell.focused().as_deref() != Some("voice-use-activity") {
                shell.key("Tab");
            }
            shell.key("Enter");
            assert!(!shell.exists("voice-no-talk-key"));
            assert!(shell.has_class("voice-mode-activity", "current"));
            assert_eq!(shell.focused().as_deref(), Some("voice-mode-activity"));
            assert!(shell.ringed());
        }
        // By voice there is nothing to tell.
        let mut shell = Harness::with(voice_page(InputMode::VoiceActivity, why));
        assert!(!shell.exists("voice-no-talk-key"));
    }
}

#[test]
fn the_voice_block_says_the_same() {
    let room = || fixtures::glass_room(&Pictures::none());
    for why in REASONS {
        let mut shell = Harness::with(push_to_talk_unread(room(), why));
        assert_eq!(shell.text("no-talk-key"), nobody_hears(why));
        let mut shell = Harness::with(with_keys_unread(room(), why));
        assert!(!shell.exists("no-talk-key"), "voice opens it");
    }
}

/// A user in a room with a key and a side button of an earlier run.
fn in_a_room_with_keys(why: Option<Unread>) -> (Harness, Asked) {
    let mut state = fixtures::glass_room(&Pictures::none());
    state.voice.input_mode = InputMode::PushToTalk;
    state.hotkeys.capturing = None;
    for (action, key) in [
        (HotkeyAction::PushToTalk, KeyName::Space),
        (HotkeyAction::ToggleMute, KeyName::Mouse(4)),
    ] {
        state.hotkeys.set(action, Some(KeyChord::new([key])));
    }
    if let Some(why) = why {
        state = with_keys_unread(state, why);
    }
    listening(state)
}

#[test]
fn a_key_nobody_reads_does_what_it_does_without_a_shortcut() {
    let press_both = |why| {
        let (mut shell, asked) = in_a_room_with_keys(why);
        while shell.focused().as_deref() != Some("mic-button") {
            shell.key("Tab");
        }
        shell.key(" ");
        shell.press("title-bar", 0.7, MouseButton::Back);
        asked.lock().unwrap().clone()
    };
    assert_eq!(
        press_both(None),
        [],
        "both are shortcuts where they are read"
    );
    for why in REASONS {
        assert_eq!(
            press_both(Some(why)),
            [Command::ToggleMute, Command::GoBack]
        );
    }
}

#[test]
fn a_capture_nobody_can_answer_ends_at_once() {
    for why in REASONS {
        let mut shell = Harness::with(with_keys_unread(page(SettingsPage::Hotkeys), why));
        shell
            .model
            .dispatch(Command::CaptureHotkey(HotkeyAction::ToggleMute));
        shell.pass();
        let state = shell.model.snapshot();
        assert_eq!(state.hotkeys.capturing, None);
        // The keys go on working in the window.
        assert_eq!(state.switcher.view, View::Settings);
        shell.key("Tab");
        assert!(shell.focused().is_some());
    }
}
