//! Headless tests of a secret among the settings of a plugin: its field opens
//! and closes, and nothing of it stays.

mod common;

use std::sync::{Arc, Mutex};

use common::{
    Harness, audit,
    key::type_text,
    plugin_settings::{
        DEALERS, PACE, RANKING, REPLACE, SECRET, SMALLEST, TABLE, WATCHING, at, edit_key, page,
        row, tab_to,
    },
};
use lurq::app::{ClipboardWriter, events::MouseButton};
use parties_ui::fixtures::{
    Pictures,
    party_plugins::{edit_settings, glass_plugin_settings_missing},
};

/// Everything the window says of a text beside the field that holds it, and
/// the state.
fn is_anywhere(shell: &Harness, text: &str) -> bool {
    let nodes = audit::nodes(&shell.tree).into_iter();
    let nodes = nodes.filter(|node| node.tag != "TextInput");
    let mut drawn = nodes.filter_map(|node| node.text);
    let state = format!("{:?}", shell.model.snapshot());
    drawn.any(|drawn| drawn.contains(text)) || state.contains(text)
}

/// The field is opened, takes the keyboard, shows marks, and is gone with what
/// was typed once it is saved.
#[test]
fn a_secret_is_replaced_and_nothing_of_it_stays() {
    let mut shell = Harness::with(page());
    shell.click(REPLACE);
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some(RANKING));
    assert!(
        shell.exists("plugin-settings-saved"),
        "an empty field is none"
    );
    type_text(&mut shell, SECRET);
    assert!(!is_anywhere(&shell, SECRET));
    assert_eq!(&*row(&shell, "ranking").text, SECRET);
    shell.click("plugin-settings-save");
    shell.pass();
    assert!(shell.exists(REPLACE) && !shell.exists(RANKING));
    assert!(row(&shell, "ranking").text.is_empty());
    assert!(!is_anywhere(&shell, SECRET));
}

/// The toolkit keeps what a field held to undo it: the one that was emptied is
/// another one.
#[test]
fn undo_brings_no_secret_back() {
    let missing = glass_plugin_settings_missing(&Pictures::none());
    for state in [page(), missing] {
        for ends in ["plugin-settings-save", "plugin-settings-reset"] {
            let mut state = state.clone();
            edit_settings(&mut state, |settings| {
                // It is the only thing that is missing, and can be saved.
                settings.rows.retain(|row| row.key == "ranking");
            });
            let mut shell = Harness::with(state);
            open_secret(&mut shell);
            type_text(&mut shell, SECRET);
            // A run of typing is one step back, to what was before it: what
            // is typed after another edit makes the secret such a step.
            shell.key("Backspace");
            type_text(&mut shell, "!");
            tab_to(&mut shell, ends);
            shell.key("Enter");
            open_secret(&mut shell);
            for _ in 0..3 {
                edit_key(&mut shell, "z");
                assert!(row(&shell, "ranking").text.is_empty(), "{ends}");
            }
        }
    }
}

/// The keyboard is in the field of the only setting, a secret.
fn open_secret(shell: &mut Harness) {
    if shell.exists("plugin-setting-0-replace") {
        shell.click("plugin-setting-0-replace");
        shell.pass();
    }
    tab_to(shell, "plugin-setting-0-input");
}

#[derive(Default)]
struct Copied(Mutex<Vec<String>>);

impl ClipboardWriter for Copied {
    fn write_text(&self, text: &str) -> bool {
        self.0.lock().expect("the clipboard").push(text.to_owned());
        true
    }
}

#[test]
fn a_secret_cannot_be_copied_or_cut() {
    let mut shell = Harness::with(page());
    let copied = Arc::new(Copied::default());
    let writer: Arc<dyn ClipboardWriter> = Arc::clone(&copied) as _;
    shell.tree.set_clipboard_writer(Some(writer));
    shell.click(REPLACE);
    shell.pass();
    type_text(&mut shell, SECRET);
    for key in ["a", "c", "x"] {
        edit_key(&mut shell, key);
    }
    assert!(copied.0.lock().expect("the clipboard").is_empty());
    assert_eq!(&*row(&shell, "ranking").text, SECRET);
}

/// Whether the field for another one is open.
fn is_open(shell: &mut Harness) -> bool {
    let is_open = shell.exists(RANKING);
    assert_ne!(is_open, shell.exists(REPLACE));
    is_open
}

/// The field is open and has the keyboard, in the smallest window or not.
fn opened(size: (u32, u32)) -> Harness {
    let mut shell = at(size, page());
    tab_to(&mut shell, REPLACE);
    shell.key("Enter");
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some(RANKING));
    shell
}

/// "Replace" that was pressed by mistake: "Reset" has nothing to take back,
/// and the field closes as the keyboard goes on.
#[test]
fn an_empty_field_closes_when_the_keyboard_goes_on() {
    for is_typed in [false, true] {
        for shift in [false, true] {
            let mut shell = opened((1440, 900));
            if is_typed {
                type_text(&mut shell, "a");
                shell.key("Backspace");
            }
            assert!(shell.exists("plugin-settings-reset-idle"));
            shell.keys("Tab", shift);
            shell.pass();
            assert!(!is_open(&mut shell));
            let next = if shift { DEALERS } else { "plugin-remove" };
            assert_eq!(shell.focused().as_deref(), Some(next));
        }
    }
    let mut shell = opened((1440, 900));
    type_text(&mut shell, SECRET);
    shell.key("Tab");
    shell.pass();
    assert!(is_open(&mut shell), "there is something in it");
}

/// The mouse goes from the open field to something else. What is pressed does
/// not move under the pointer before it is let go, so that the press counts,
/// and the field is closed after it.
#[test]
fn a_press_that_closes_the_field_hits_what_it_is_aimed_at() {
    type Did = fn(&mut Harness) -> bool;
    let presses: [(&str, Did); 4] = [
        ("plugin-remove", |shell| shell.model.prompt().is_some()),
        (DEALERS, |shell| shell.model.prompt().is_some()),
        (WATCHING, |shell| &*row(shell, "watching").text == "false"),
        // A list leaves the keyboard where it is until something is chosen.
        (PACE, |shell| {
            shell.click("list-option-2");
            &*row(shell, "pace").text == "quick"
        }),
    ];
    for size in [(1440, 900), SMALLEST] {
        for (aim, did) in presses {
            let mut shell = opened(size);
            let mut node = shell.tree.get_element_by_id_mut(aim).expect("it is there");
            node.scroll_into_view();
            shell.pass();
            let before = shell.bounds(aim);
            let at = (before.0 + before.2 / 2.0, before.1 + before.3 / 2.0);
            shell.tree.mouse_move(at.0, at.1);
            shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
            shell.pass();
            assert_eq!(shell.bounds(aim), before, "{size:?} {aim}");
            shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
            shell.pass();
            assert!(did(&mut shell), "{size:?} {aim}");
            shell.pass();
            assert!(!is_open(&mut shell), "{size:?} {aim}");
        }
    }
}

/// A press into another field takes the keyboard at once, and one on nothing
/// lets it go.
#[test]
fn a_press_into_another_field_or_beside_it_closes_it() {
    for (aim, has_it) in [(TABLE, Some(TABLE)), ("plugin-setting-0-label", None)] {
        let mut shell = opened((1440, 900));
        shell.click(aim);
        shell.pass();
        assert!(!is_open(&mut shell), "{aim}");
        assert_eq!(shell.focused().as_deref(), has_it);
    }
}
