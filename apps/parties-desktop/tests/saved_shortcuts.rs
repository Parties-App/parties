//! What the client database keeps of the shortcuts: the last change, whatever
//! the order in which the runtime gets to the writes, and in spite of a write
//! that failed.

mod support;

use std::path::Path;
use std::sync::{Arc, Mutex};

use parties_desktop::paths::DataDir;
use parties_desktop::services::fake::Fakes;
use parties_store::Store;
use parties_store::settings::{HotkeyAction, HotkeySettings, Key, Modifiers};
use parties_ui::model::{self, ShellState};
use parties_ui::{Command, ShellModel};
use support::{choose_shortcuts, setup, shows, soon, start, stored, until};

/// Gives three actions a key each.
fn choose_three(data: &Path) {
    choose_shortcuts(
        data,
        &[
            (HotkeyAction::ToggleMute, Modifiers::ALT, Key::Code(0x4D)),
            (HotkeyAction::ToggleDeafen, Modifiers::ALT, Key::Code(0x44)),
            (HotkeyAction::ToggleCamera, Modifiers::ALT, Key::Code(0x43)),
        ],
    );
}

fn take_away(model: &ShellModel, action: model::HotkeyAction) {
    model.dispatch(Command::SetHotkey(action, None));
}

/// The actions that have keys in the database of a client that has ended.
fn kept(data: &Path) -> Vec<HotkeyAction> {
    let path = DataDir::custom(data.to_owned()).database();
    let store = Store::open(&path).expect("the client database");
    let kept: HotkeySettings = store.hotkey_settings().expect("readable");
    let actions = HotkeyAction::ALL.iter().copied();
    actions
        .filter(|action| kept.chord(*action).is_some())
        .collect()
}

/// Two changes of one turn on a runtime that begins with the task it was
/// given last, and writes one after the other: a write that carried the set of
/// its own change would put the older set over the newer. The end of the client
/// comes right after them.
#[test]
fn the_last_change_is_the_one_that_is_kept() {
    let data = tempfile::tempdir().expect("a directory");
    choose_three(data.path());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        // That it is such a runtime: tokio promises no order.
        let ran = Arc::new(Mutex::new(Vec::new()));
        let in_order_of_running = Arc::clone(&ran);
        soon(tokio::spawn(async move {
            for task in [1, 2] {
                let ran = Arc::clone(&in_order_of_running);
                tokio::spawn(async move { ran.lock().expect("whole").push(task) });
            }
        }))
        .await
        .expect("spawned");
        until("both ran", || ran.lock().expect("whole").len() == 2).await;
        assert_eq!(*ran.lock().expect("whole"), [2, 1], "the older one last");

        let shell = start(setup(data.path(), false), &Fakes::new()).await;
        let model = shell.model();
        soon(tokio::spawn(async move {
            take_away(&model, model::HotkeyAction::ToggleMute);
            take_away(&model, model::HotkeyAction::ToggleDeafen);
        }))
        .await
        .expect("dispatched");
        soon(shell.stop()).await;
    });
    assert_eq!(kept(data.path()), [HotkeyAction::ToggleCamera]);
}

/// How often the window says that the shortcuts were not saved.
fn told(state: &ShellState) -> usize {
    let failures = state.toasts.iter();
    failures
        .filter(|toast| toast.text.contains("The shortcuts could not be saved."))
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_that_fails_is_told_once_and_the_next_change_is_kept() {
    let data = tempfile::tempdir().expect("a directory");
    choose_three(data.path());
    let shell = start(setup(data.path(), false), &Fakes::new()).await;
    let model = shell.model();
    let path = DataDir::custom(data.path().to_owned()).database();
    let outside = rusqlite::Connection::open(&path).expect("a second connection");
    outside
        .execute_batch(
            "CREATE TRIGGER full BEFORE DELETE ON settings
                 BEGIN SELECT RAISE(ABORT, 'the disk is full'); END;",
        )
        .expect("the trigger");
    take_away(&model, model::HotkeyAction::ToggleMute);
    let state = shows(&model, "that it was not saved", |state| told(state) > 0).await;
    assert_eq!(told(&state), 1);

    outside.execute_batch("DROP TRIGGER full").expect("dropped");
    drop(outside);
    take_away(&model, model::HotkeyAction::ToggleDeafen);
    stored(&shell, HotkeyAction::ToggleDeafen, None).await;
    // Fewer if the notice has had its time meanwhile.
    assert!(told(&model.snapshot()) <= 1);
    soon(shell.stop()).await;
    assert_eq!(kept(data.path()), [HotkeyAction::ToggleCamera]);
}
