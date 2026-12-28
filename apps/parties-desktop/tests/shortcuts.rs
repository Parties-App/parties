//! The shortcuts and the Hotkeys page, end to end on the fake keyboard: a
//! client begins without any; a capture ends with its page and with the
//! focus, and keys another action has are not taken from it unasked.

mod support;

use parties_desktop::services::Services;
use parties_desktop::services::fake::Fakes;
use parties_desktop::shell::Shell;
use parties_store::settings::{Chord, HotkeyAction, Key, Modifiers};
use parties_ui::Command;
use parties_ui::model::{self, KeyReader, RoomId, SettingsPage, View};
use support::{
    CTRL_SHIFT, POLL, STEP, TestServer, Wire, capture_shortcut, choose_shortcuts, join_party,
    make_identity, settled, setup, shown_keys, shows, soon, start, until,
};

/// Lets go of every key, and gives the thread that reads the keys the
/// time to see them up: it looks every eight milliseconds.
async fn let_go(fakes: &Fakes) {
    fakes.keys.release();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
}

/// Gives the thread that reads the keys the time to do what it must not.
async fn pause() {
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
}

/// Waits until the database holds `wanted` for `action`.
async fn stored(shell: &Shell, action: HotkeyAction, wanted: Option<&Chord>) {
    let core = shell.core().expect("running");
    let deadline = tokio::time::Instant::now() + STEP;
    loop {
        let settings = soon(core.with_store(|store| store.hotkey_settings().expect("readable")))
            .await
            .expect("the core is running");
        if settings.chord(action) == wanted {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the database never held {wanted:?} for {action:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// Waits until a capture has seen the keys as they are now: the first of
/// two more readings may have begun before them.
async fn captured(fakes: &Fakes) {
    let before = fakes.keys.capture_readings();
    until("the capture reads the keys", || {
        fakes.keys.capture_readings() >= before + 2
    })
    .await;
}

/// Presses and lets go of the keys a capture that runs is to take.
async fn answer(fakes: &Fakes, modifiers: Modifiers, key: Key) {
    captured(fakes).await;
    fakes.keys.hold(modifiers, &[key]);
    captured(fakes).await;
    let_go(fakes).await;
}

/// Presses and lets go of keys nobody waits for.
async fn press(fakes: &Fakes, modifiers: Modifiers, key: Key) {
    pause().await;
    fakes.keys.hold(modifiers, &[key]);
    pause().await;
    let_go(fakes).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_begins_without_shortcuts_and_keeps_the_ones_that_were_chosen() {
    let data = tempfile::tempdir().expect("a directory");
    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();
    for action in model::HotkeyAction::ALL {
        assert_eq!(shown_keys(&shell, action), None, "{action:?}");
    }
    // In either mode there is nothing to read the keys for.
    for mode in model::InputMode::ALL {
        model.dispatch(Command::SetInputMode(mode));
        press(&fakes, Modifiers::NONE, Key::Mouse(4)).await;
        assert!(shell.hotkeys_idle() && !shell.talking(), "{mode:?}");
    }
    assert_eq!(fakes.keys.readings(), 0, "nobody read the keys");
    model.dispatch(Command::SetInputMode(model::InputMode::VoiceActivity));
    soon(shell.stop()).await;
    drop(shell);

    // The database exists, and its user has now chosen one.
    choose_shortcuts(
        data.path(),
        &[(HotkeyAction::ToggleMute, CTRL_SHIFT, Key::Code(0x4D))],
    );
    let shell = start(setup(data.path(), false), &fakes).await;
    let mute = model::HotkeyAction::ToggleMute;
    until("the chosen shortcut on the page", || {
        shown_keys(&shell, mute).as_deref() == Some("Ctrl + Shift + M")
    })
    .await;
    for action in model::HotkeyAction::ALL {
        assert_eq!(shown_keys(&shell, action).is_some(), action == mute);
    }
    until("the keys are read", || !shell.hotkeys_idle()).await;
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clearing_takes_every_shortcut_and_ends_what_was_being_chosen() {
    let data = tempfile::tempdir().expect("a directory");
    let chosen = [
        (HotkeyAction::ToggleMute, CTRL_SHIFT, Key::Code(0x4D)),
        (HotkeyAction::PushToTalk, Modifiers::NONE, Key::Mouse(4)),
    ];
    choose_shortcuts(data.path(), &chosen);
    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();
    model.dispatch(Command::ShowView(View::Settings));
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
    let camera = model::HotkeyAction::ToggleCamera;
    until("the chosen shortcuts on the page", || {
        model.hotkeys().any_set()
    })
    .await;

    // The question about a clash goes, and its answer with it: what comes
    // too late gives nobody the keys.
    capture_shortcut(&shell, camera);
    answer(&fakes, CTRL_SHIFT, Key::Code(0x4D)).await;
    shows(&model, "the question", |_| model.hotkeys().clash.is_some()).await;
    model.dispatch(Command::ClearHotkeys);
    assert_eq!(model.hotkeys().clash, None);
    model.dispatch(Command::KeepHotkeyFor(camera));
    for action in HotkeyAction::ALL {
        stored(&shell, *action, None).await;
    }
    until("nothing reads the keys", || shell.hotkeys_idle()).await;
    pause().await;
    assert!(!model.hotkeys().any_set());

    // A capture ends at once, and the keys are no answer to it.
    capture_shortcut(&shell, camera);
    assert!(shell.capturing_shortcut());
    model.dispatch(Command::ClearHotkeys);
    assert!(!shell.capturing_shortcut());
    assert_eq!(model.hotkeys().capturing, None);
    press(&fakes, Modifiers::ALT, Key::Code(0x47)).await;
    assert_eq!(shown_keys(&shell, camera), None);
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_capture_ends_with_its_page_and_its_focus_and_asks_about_a_clash() {
    let data = tempfile::tempdir().expect("a directory");
    choose_shortcuts(
        data.path(),
        &[
            (HotkeyAction::ToggleMute, CTRL_SHIFT, Key::Code(0x4D)),
            (HotkeyAction::ToggleDeafen, CTRL_SHIFT, Key::Code(0x44)),
        ],
    );
    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();
    model.dispatch(Command::ShowView(View::Settings));
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
    let camera = model::HotkeyAction::ToggleCamera;

    // Another page of Settings ends the capture: in the window at once,
    // and for the keys too.
    capture_shortcut(&shell, camera);
    assert!(shell.capturing_shortcut());
    model.dispatch(Command::ShowSettingsPage(SettingsPage::VoiceAndAudio));
    assert_eq!(model.hotkeys().capturing, None);
    until("the keys are no longer captured", || {
        !shell.capturing_shortcut()
    })
    .await;
    // Keys pressed now are no answer to anything.
    fakes.keys.hold(Modifiers::ALT, &[Key::Code(0x47)]);
    pause().await;
    let_go(&fakes).await;
    assert_eq!(shown_keys(&shell, camera), None);

    // The window loses the focus: the capture ends.
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
    capture_shortcut(&shell, camera);
    assert_eq!(model.hotkeys().capturing, Some(camera), "the page was new");
    fakes.window.set_in_front(false);
    shows(&model, "the capture ended with the focus", |_| {
        model.hotkeys().capturing.is_none()
    })
    .await;
    until("the keys are no longer captured", || {
        !shell.capturing_shortcut()
    })
    .await;
    fakes.window.set_in_front(true);

    // The keys of "Toggle mute", captured for the camera: the page asks,
    // and the camera keeps them.
    capture_shortcut(&shell, camera);
    answer(&fakes, CTRL_SHIFT, Key::Code(0x4D)).await;
    shows(&model, "the question", |_| model.hotkeys().clash.is_some()).await;
    let clash = model.hotkeys().clash.expect("a clash");
    assert_eq!(
        (clash.action, clash.holder, clash.keys.label().as_str()),
        (camera, model::HotkeyAction::ToggleMute, "Ctrl + Shift + M")
    );
    assert_eq!(shown_keys(&shell, camera), None, "nothing is taken unasked");
    model.dispatch(Command::KeepHotkeyFor(camera));
    until("the keys on the camera", || {
        shown_keys(&shell, camera).as_deref() == Some("Ctrl + Shift + M")
            && shown_keys(&shell, model::HotkeyAction::ToggleMute).is_none()
    })
    .await;
    let ctrl_shift_m = Chord::new(CTRL_SHIFT, &[Key::Code(0x4D)]).expect("a chord");
    stored(&shell, HotkeyAction::ToggleCamera, Some(&ctrl_shift_m)).await;
    stored(&shell, HotkeyAction::ToggleMute, None).await;

    // The cross of the page takes a shortcut away.
    model.dispatch(Command::SetHotkey(model::HotkeyAction::ToggleDeafen, None));
    stored(&shell, HotkeyAction::ToggleDeafen, None).await;

    soon(shell.stop()).await;
    drop(shell);

    // The next run shows what the database keeps.
    let shell = start(setup(data.path(), false), &fakes).await;
    until("the kept shortcuts on the page", || {
        shown_keys(&shell, camera).as_deref() == Some("Ctrl + Shift + M")
            && shown_keys(&shell, model::HotkeyAction::ToggleMute).is_none()
            && shown_keys(&shell, model::HotkeyAction::ToggleDeafen).is_none()
    })
    .await;
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_user_is_asked_for_the_keys_when_they_use_shortcuts() {
    let data = tempfile::tempdir().expect("a directory");
    let fakes = Fakes::new();
    fakes.keys.hold_back(true);
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();

    // Without a shortcut there is nothing to hold back and nothing to ask
    // for, whichever mode is chosen.
    let talk = model::HotkeyAction::PushToTalk;
    model.dispatch(Command::SetInputMode(model::InputMode::PushToTalk));
    model.dispatch(Command::ClearHotkeys);
    pause().await;
    assert!(!model.hotkeys().held_back());
    assert!(fakes.keys.asked().is_empty());

    // The first keys that are set: asked once, and the page says that they
    // are held back.
    model.dispatch(Command::ShowView(View::Settings));
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
    capture_shortcut(&shell, talk);
    answer(&fakes, Modifiers::ALT, Key::Code(0x47)).await;
    until("asked once", || fakes.keys.asked() == [false]).await;
    shows(&model, "the shortcuts are held back", |_| {
        model.hotkeys().held_back()
    })
    .await;

    // Voice needs no key, and push to talk has one now.
    model.dispatch(Command::SetInputMode(model::InputMode::VoiceActivity));
    pause().await;
    assert_eq!(fakes.keys.asked(), [false]);
    model.dispatch(Command::SetInputMode(model::InputMode::PushToTalk));
    until("asked again", || fakes.keys.asked() == [false, false]).await;

    // The button of the page insists, and the note goes with the answer.
    model.dispatch(Command::AllowHotkeysEverywhere);
    until("asked with force", || {
        fakes.keys.asked() == [false, false, true]
    })
    .await;
    assert!(model.hotkeys().held_back(), "nothing was allowed yet");
    fakes.keys.hold_back(false);
    shows(&model, "the shortcuts work everywhere", |_| {
        !model.hotkeys().held_back()
    })
    .await;
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_client_cannot_do_has_no_row_and_keeps_its_keys_out_of_force() {
    let data = tempfile::tempdir().expect("a directory");
    let camera_keys = Chord::new(CTRL_SHIFT, &[Key::Code(0x43)]).expect("a chord");
    choose_shortcuts(
        data.path(),
        &[(HotkeyAction::ToggleCamera, CTRL_SHIFT, Key::Code(0x43))],
    );
    let fakes = Fakes::new();
    let services = Services {
        unavailable_actions: &[model::HotkeyAction::ToggleCamera],
        ..fakes.services(0)
    };
    let shell = soon(Shell::start(setup(data.path(), false), services))
        .await
        .expect("the shell starts");
    let model = shell.model();
    let mute = model::HotkeyAction::ToggleMute;
    let has_row = || (model.hotkeys().shortcut(model::HotkeyAction::ToggleCamera)).is_some();
    assert!(!has_row() && !model.hotkeys().any_set());
    press(&fakes, CTRL_SHIFT, Key::Code(0x43)).await;
    assert!(shell.hotkeys_idle(), "no key is read for it");
    assert_eq!(fakes.keys.readings(), 0);

    // Beside another shortcut it stays out of force, and "Clear all" clears
    // what the page shows.
    model.dispatch(Command::ShowView(View::Settings));
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
    capture_shortcut(&shell, mute);
    answer(&fakes, CTRL_SHIFT, Key::Code(0x4D)).await;
    until("the keys of the mute", || {
        shown_keys(&shell, mute).as_deref() == Some("Ctrl + Shift + M")
    })
    .await;
    assert!(!has_row());
    // Written before the next change is: each change writes on its own.
    let ctrl_shift_m = Chord::new(CTRL_SHIFT, &[Key::Code(0x4D)]).expect("a chord");
    stored(&shell, HotkeyAction::ToggleMute, Some(&ctrl_shift_m)).await;
    model.dispatch(Command::ClearHotkeys);
    stored(&shell, HotkeyAction::ToggleMute, None).await;
    until("no key is read", || shell.hotkeys_idle()).await;
    stored(&shell, HotkeyAction::ToggleCamera, Some(&camera_keys)).await;

    // Its keys for another action: the page has no row to ask about, so it
    // gives them up.
    capture_shortcut(&shell, mute);
    answer(&fakes, CTRL_SHIFT, Key::Code(0x43)).await;
    until("the same keys for the mute", || {
        shown_keys(&shell, mute).as_deref() == Some("Ctrl + Shift + C")
    })
    .await;
    assert_eq!(model.hotkeys().clash, None);
    stored(&shell, HotkeyAction::ToggleMute, Some(&camera_keys)).await;
    stored(&shell, HotkeyAction::ToggleCamera, None).await;
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn keys_heard_in_front_only_work_and_the_window_knows_it() {
    let data = tempfile::tempdir().expect("a directory");
    choose_shortcuts(
        data.path(),
        &[(HotkeyAction::PushToTalk, Modifiers::NONE, Key::Mouse(4))],
    );
    let fakes = Fakes::new();
    fakes.keys.only_in_front();
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();
    assert_eq!(model.hotkeys().reader, KeyReader::InFrontForGood);
    model.dispatch(Command::SetInputMode(model::InputMode::PushToTalk));
    assert!(!model.hotkeys().never_talks(model::InputMode::PushToTalk));
    until("the keys are read", || !shell.hotkeys_idle()).await;
    fakes.keys.hold(Modifiers::NONE, &[Key::Mouse(4)]);
    until("the microphone opens", || shell.talking()).await;
    fakes.keys.release();
    until("and closes", || !shell.talking()).await;
    assert_eq!(model.hotkeys().reader, KeyReader::InFrontForGood);
    soon(shell.stop()).await;

    // A run that leaves the keys alone says that, and not where they are heard.
    let mut services = fakes.services(0);
    services.read_no_keys();
    let shell = soon(Shell::start(setup(data.path(), false), services))
        .await
        .expect("the shell starts");
    let hotkeys = shell.model().hotkeys();
    assert_eq!(hotkeys.unread(), Some(model::Unread::OffForThisRun));
    assert!(hotkeys.never_talks(model::InputMode::PushToTalk));
    soon(shell.stop()).await;
}

/// Waits until the thread that reads the keys has done a whole turn with the
/// keys and the shortcuts as they are now. It may be in the middle of one: the
/// next reading can belong to that, the second not, and the third says that
/// the turn of the second is over.
async fn asked_for(fakes: &Fakes) {
    let before = fakes.keys.readings();
    until("the keys are read", || fakes.keys.readings() >= before + 3).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_system_that_falls_silent_opens_no_microphone_and_the_window_does() {
    let hosted = tempfile::tempdir().expect("a directory");
    let server = TestServer::start(hosted.path());
    let mut owner = Wire::claim(&server, 1).await;
    let data = tempfile::tempdir().expect("a directory");
    choose_shortcuts(
        data.path(),
        &[
            (HotkeyAction::PushToMute, Modifiers::NONE, Key::Code(0x56)),
            (HotkeyAction::ToggleDeafen, CTRL_SHIFT, Key::Code(0x44)),
        ],
    );
    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    let model = shell.model();
    make_identity(&shell).await;
    join_party(&shell, owner.create_code().await).await;
    model.dispatch(Command::JoinRoom(RoomId(owner.voice_room())));
    shows(&model, "in the room", |state| state.me.room.is_some()).await;

    fakes.keys.hold(Modifiers::NONE, &[Key::Code(0x56)]);
    shows(&model, "muted by the key", |state| state.me.muted).await;
    fakes.keys.fall_silent(true);
    asked_for(&fakes).await;
    // Nobody hears that the key goes up, and another shortcut changes.
    fakes.keys.release();
    model.dispatch(Command::SetHotkey(model::HotkeyAction::ToggleDeafen, None));
    stored(&shell, HotkeyAction::ToggleDeafen, None).await;
    settled(&shell).await;
    asked_for(&fakes).await;
    settled(&shell).await;
    assert!(model.me().muted, "nobody said that the key is up");

    // The button of the window opens the microphone, and it stays open.
    model.dispatch(Command::ToggleMute);
    shows(&model, "unmuted by the button", |state| !state.me.muted).await;
    fakes.keys.fall_silent(false);
    asked_for(&fakes).await;
    settled(&shell).await;
    assert!(!model.me().muted);
    soon(shell.stop()).await;
    server.shutdown().await;
}
