//! The shortcuts: every action keeps the one that is set and has none
//! otherwise, whatever the database says about it.

mod common;

use common::{dir, rows};
use parties_store::Store;
use parties_store::settings::{Chord, HotkeyAction, HotkeySettings, Key, Modifiers};
use rusqlite::Connection;

#[test]
fn every_action_takes_a_shortcut_and_loses_it() {
    let mut store = Store::open_in_memory().expect("a database in memory");
    let chord = Chord::new(
        Modifiers::CTRL.with(Modifiers::ALT).with(Modifiers::META),
        &[
            Key::Code(0),
            Key::Code(u32::MAX),
            Key::Mouse(1),
            Key::Mouse(16),
        ],
    )
    .unwrap();
    assert_eq!(chord.keys().len(), 4);
    assert!(chord.modifiers().contains(Modifiers::META));

    for &action in HotkeyAction::ALL {
        for keys in [Some(chord.clone()), None] {
            let mut hotkeys = HotkeySettings::default();
            hotkeys.set(action, keys.clone());
            store.set_hotkey_settings(&hotkeys).unwrap();
            let read = store.hotkey_settings().unwrap();
            assert_eq!(read.chord(action), keys.as_ref(), "{action:?}");
            // The other actions are untouched.
            for &other in HotkeyAction::ALL {
                if other != action {
                    assert_eq!(read.chord(other), None);
                }
            }
        }
    }

    let mut hotkeys = HotkeySettings::default();
    for &action in HotkeyAction::ALL {
        hotkeys.set(action, Some(chord.clone()));
    }
    store.set_hotkey_settings(&hotkeys).unwrap();
    hotkeys.clear();
    assert_eq!(hotkeys, HotkeySettings::default());
    store.set_hotkey_settings(&hotkeys).unwrap();
    assert_eq!(store.hotkey_settings().unwrap(), HotkeySettings::default());
}

#[test]
fn a_shortcut_that_was_taken_away_is_one_that_was_never_set() {
    let dir = dir();
    let path = dir.path().join("client.sqlite");
    drop(Store::open(&path).unwrap());
    // "none" is what a client wrote for a shortcut that was taken away,
    // when an action without a row still had one.
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO settings (key, value) VALUES
            ('hotkeys.toggle-camera', 'none'),
            ('hotkeys.toggle-mute', '3:k77');",
    )
    .unwrap();

    let mut store = Store::open(&path).unwrap();
    let mut hotkeys = store.hotkey_settings().unwrap();
    let chosen = Chord::new(Modifiers::CTRL.with(Modifiers::SHIFT), &[Key::Code(77)]);
    for &action in HotkeyAction::ALL {
        let expected = chosen
            .as_ref()
            .filter(|_| action == HotkeyAction::ToggleMute);
        assert_eq!(hotkeys.chord(action), expected, "{action:?}");
    }

    // Only a shortcut that is set is written.
    store.set_hotkey_settings(&hotkeys).unwrap();
    assert_eq!(rows(&conn, "hotkeys"), 1);
    hotkeys.set(HotkeyAction::ToggleMute, None);
    store.set_hotkey_settings(&hotkeys).unwrap();
    assert_eq!(rows(&conn, "hotkeys"), 0);
}
