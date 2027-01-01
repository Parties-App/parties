//! What a plugin says of itself stays in the place it has on the page and in
//! its dialogs, whatever it is made of.

mod common;

use common::Harness;
use parties_plugin_api::manifest::SettingKind;
use parties_ui::{
    fixtures::{
        Pictures,
        party_plugins::{
            WORD_DUEL, edit, edit_settings, glass_plugin_channels, glass_plugin_not_added,
            glass_plugin_offered, glass_plugin_on_its_way, glass_plugin_remove,
            glass_plugin_settings, glass_plugin_settings_missing, glass_plugin_settings_wrong,
            glass_plugins,
        },
    },
    model::{AdminChannel, ChannelId, PluginDialog, PluginStep, Prompt, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
    view_model::ShellModel,
};

/// As many bytes as the notice of a plugin may have, and more than any other
/// text of one.
const LONGEST: usize = 2000;
/// As many bytes as the name of one may have that a client takes.
const LONGEST_NAME: usize = 256;
/// A word that fills more than half of a line of a dialog's title, in the font
/// of the program: how many lines it makes does not hang on the fonts of the
/// system.
const HALF_A_LINE: &str = "WWWWWWWWWWWWWWWWWW ";
/// The same for the texts of a dialog: one word to a line.
const WIDE: &str = "WWWWWWWWWWWWWWWWWWWW ";
/// The smallest window there is.
const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);

/// One word without end, words that leave half of every line empty, letters of both directions, characters no font has,
/// one cluster without end, joined people, and what turns the text around it.
const REPEATED: [&str; 9] = [
    "W",
    HALF_A_LINE,
    "\u{5d0}b ",
    "\u{10ffff}",
    "\u{301}",
    "\u{1f468}\u{200d}",
    "\u{645}",
    "\u{202e}\u{2066}x",
    "\u{fdfd}",
];

/// What a line of a setting is made of.
const PARTS: [&str; 13] = [
    "label", "hint", "gone", "field", "input", "switch", "roles", "more", "choose", "set",
    "replace", "wrong", "needed",
];

fn long(piece: &str) -> String {
    piece.repeat(LONGEST / piece.len())
}

/// `state` with every text of its plugins, and of its dialog, made of `text`.
fn saying(mut state: ShellState, text: &str) -> ShellState {
    edit(&mut state, |page| {
        for row in &mut page.rows {
            row.name = text.to_owned();
        }
        if let Some(adding) = &mut page.on_its_way {
            adding.name = text.to_owned();
        }
        let chosen = page.chosen.as_mut().expect("a plugin");
        chosen.name = text.to_owned();
        chosen.summary = text.to_owned();
        chosen.version = text.to_owned();
        chosen.channels = text.to_owned();
        for notice in &mut chosen.notices {
            notice.text = text.to_owned();
        }
        for ability in chosen.abilities.iter_mut().flatten() {
            ability.what = text.to_owned();
            ability.means = text.to_owned();
        }
    });
    match &mut state.prompt {
        Some(Prompt::Plugin(PluginDialog::Channels(dialog))) => {
            dialog.name = text.to_owned();
            // The list is as high as it gets.
            dialog.elsewhere = true;
            dialog.channels = vec![dialog.channels[0].clone(); 9];
            for (id, channel) in (100..).zip(&mut dialog.channels) {
                channel.channel = AdminChannel::Text(ChannelId(id));
                channel.name = text.to_owned();
            }
        }
        Some(Prompt::Plugin(PluginDialog::Remove(dialog))) => dialog.name = text.to_owned(),
        Some(Prompt::Plugin(PluginDialog::Add(dialog))) => {
            dialog.name = text.to_owned();
            dialog.about = text.to_owned();
            for ability in &mut dialog.abilities {
                ability.what = text.to_owned();
                ability.means = text.to_owned();
            }
        }
        Some(Prompt::Plugin(PluginDialog::NotAdded(dialog))) => {
            dialog.title = text.to_owned();
            dialog.text = text.to_owned();
        }
        _ => {}
    }
    state
}

/// Whether the element is no further left and right than the one around it.
fn is_across(shell: &mut Harness, id: &str, around: &str) -> bool {
    let (inner, outer) = (shell.bounds(id), shell.bounds(around));
    inner.0 >= outer.0 - 0.5 && inner.0 + inner.2 <= outer.0 + outer.2 + 0.5
}

#[test]
fn no_text_of_a_plugin_leaves_its_place() {
    let none = Pictures::none();
    for piece in REPEATED {
        let text = long(piece);
        let mut shell = Harness::with(saying(glass_plugins(&none, WORD_DUEL), &text));
        for id in ["plugin-row-0", "plugin-row-3"] {
            assert!(is_across(&mut shell, id, "plugins-list"), "{piece:?}");
            // A name takes one line, however long it is.
            assert_eq!(shell.bounds(id).3, 56.0, "{piece:?}");
        }
        for id in [
            "plugin-title",
            "plugin-summary",
            "plugin-version",
            "plugin-switch",
            "plugin-notice-0",
            "plugin-may-0",
            "plugin-channels-hint",
            "plugin-channels",
            "plugin-remove",
        ] {
            assert!(is_across(&mut shell, id, "plugin-detail"), "{piece:?} {id}");
        }
    }
}

/// The buttons of a dialog are in the window whatever the plugin is called.
#[test]
fn no_name_pushes_the_buttons_of_a_dialog_away() {
    let none = Pictures::none();
    for piece in REPEATED {
        let text = piece.repeat(LONGEST_NAME / piece.len());
        let states = [
            (glass_plugin_channels(&none), "plugin-channels-done"),
            (glass_plugin_remove(&none), "prompt-accept"),
            (glass_plugin_not_added(&none), "plugin-choose-another"),
        ];
        for (state, button) in states {
            for size in [(1440, 900), SMALLEST] {
                let model = ShellModel::new(saying(state.clone(), &text));
                let mut shell = Harness::on_model_in(model, false, size);
                assert!(is_across(&mut shell, button, "prompt"), "{piece:?}");
                let bounds = shell.bounds(button);
                let bottom = bounds.1 + bounds.3;
                assert!(bottom < size.1 as f32, "{piece:?} {size:?}: {bounds:?}");
            }
        }
    }
}

/// How many lines a text makes hangs on its letters, and nobody can reckon it
/// from their number: here a line holds a third of what it usually does. The
/// buttons stay in the window and on the dialog, whatever scrolls over them.
#[test]
fn no_number_of_lines_pushes_the_buttons_of_a_dialog_away() {
    let none = Pictures::none();
    for times in [6, 19, LONGEST / WIDE.len()] {
        let text = WIDE.repeat(times);
        let dialogs = [
            (glass_plugin_channels(&none), &["plugin-channels-done"][..]),
            (
                glass_plugin_remove(&none),
                &["prompt-cancel", "prompt-accept"],
            ),
            (
                glass_plugin_offered(&none, true),
                &["prompt-cancel", "prompt-accept"],
            ),
            (
                glass_plugin_not_added(&none),
                &["prompt-cancel", "plugin-choose-another"],
            ),
        ];
        for (state, buttons) in dialogs {
            for size in [(1440, 900), SMALLEST] {
                let model = ShellModel::new(saying(state.clone(), &text));
                let mut shell = Harness::on_model_in(model, false, size);
                let dialog = shell.bounds("prompt");
                let foot = dialog.1 + dialog.3;
                assert!(foot <= size.1 as f32, "{times} {size:?}: {dialog:?}");
                for button in buttons {
                    let bounds = shell.bounds(button);
                    let bottom = bounds.1 + bounds.3;
                    assert!(bottom < foot, "{times} {size:?} {button}: {bounds:?}");
                }
            }
        }
    }
}

/// What a file says of itself may take more than the smallest window has: all of
/// the question is a scroll away then, and nothing of it beside the dialog.
#[test]
fn nothing_in_a_file_leaves_the_question_or_the_notice() {
    let none = Pictures::none();
    for piece in REPEATED {
        let text = piece.repeat(LONGEST_NAME / piece.len());
        for size in [(1440, 900), SMALLEST] {
            let state = saying(glass_plugin_offered(&none, true), &text);
            let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
            let dialog = shell.bounds("prompt");
            assert!(dialog.1 + dialog.3 < size.1 as f32, "{piece:?} {size:?}");
            for id in [
                "prompt-title",
                "prompt-body",
                "plugin-offered-may",
                "plugin-offered-may-1",
                "prompt-accept",
            ] {
                assert!(is_across(&mut shell, id, "prompt"), "{piece:?} {id}");
            }
            for _ in 0..8 {
                if shell.focused().as_deref() == Some("prompt-accept") {
                    break;
                }
                shell.key("Tab");
            }
            shell.pass();
            let button = shell.bounds("prompt-accept");
            let bottom = button.1 + button.3;
            assert!(bottom <= dialog.1 + dialog.3 + 0.5, "{piece:?} {size:?}");

            let state = glass_plugin_on_its_way(&none, PluginStep::Sending(40));
            let model = ShellModel::new(saying(state, &text));
            let mut shell = Harness::on_model_in(model, false, size);
            let list = shell.bounds("plugins-list");
            let notice = shell.bounds("plugin-adding");
            assert!(notice.1 + notice.3 < list.1, "{piece:?} {size:?}");
            for id in ["plugin-adding-name", "plugin-adding-stop"] {
                assert!(is_across(&mut shell, id, "plugin-adding"), "{piece:?} {id}");
            }
        }
    }
}

/// The title has a bound of its own.
#[test]
fn a_title_takes_three_lines_at_most_and_is_there_whole() {
    let none = Pictures::none();
    let name = HALF_A_LINE.repeat(LONGEST_NAME / HALF_A_LINE.len());
    for state in [glass_plugin_channels(&none), glass_plugin_remove(&none)] {
        let state = saying(state, &name);
        let Some(Prompt::Plugin(dialog)) = &state.prompt else {
            panic!("a dialog about a plugin");
        };
        let whole = dialog.title();
        let mut shell = Harness::with(state);
        assert_eq!(shell.bounds("prompt-title").3, 60.0);
        // What is read out is not cut.
        assert!(whole.contains(&name));
        assert_eq!(shell.text("prompt-title"), whole);
        // The dialog is placed by the height it has.
        let (_, y, _, height) = shell.bounds("prompt");
        assert_eq!(y, ((900.0 - height) / 2.0 - 20.0).round());
    }
}

/// Every text of every setting, and as many roles as a name may be long: each
/// line stays in the card, and its control in it.
#[test]
fn nothing_of_a_setting_leaves_its_line() {
    let none = Pictures::none();
    for piece in REPEATED {
        let text = long(piece);
        let name = piece.repeat(LONGEST_NAME / piece.len());
        for size in [(1440, 900), SMALLEST] {
            for state in [
                glass_plugin_settings(&none),
                glass_plugin_settings_wrong(&none),
                glass_plugin_settings_missing(&none),
            ] {
                let mut state = state;
                edit_settings(&mut state, |settings| {
                    settings.name.clone_from(&name);
                    for row in &mut settings.rows {
                        row.label.clone_from(&name);
                        row.hint.clone_from(&text);
                        row.saved.clone_from(&text);
                        for role in &mut row.roles {
                            role.name.clone_from(&name);
                        }
                        if let SettingKind::Choice { choices, .. } = &mut row.kind {
                            for choice in choices {
                                choice.label.clone_from(&name);
                            }
                        }
                    }
                });
                let model = ShellModel::new(state);
                let mut shell = Harness::on_model_in(model, false, size);
                for place in 0..6 {
                    let line = format!("plugin-setting-{place}");
                    assert!(is_across(&mut shell, &line, "plugin-settings"));
                    for part in PARTS {
                        let id = format!("{line}-{part}");
                        if shell.exists(&id) {
                            let inside = is_across(&mut shell, &id, &line);
                            assert!(inside, "{piece:?} {size:?} {id}");
                        }
                    }
                }
                let bar = shell.bounds("plugin-settings-bar");
                assert_eq!(bar.3, 56.0);
                for id in ["plugin-settings-reset", "plugin-settings-save"] {
                    let id = match shell.exists(id) {
                        true => id.to_owned(),
                        false => format!("{id}-idle"),
                    };
                    assert!(is_across(&mut shell, &id, "plugin-settings-bar"), "{id}");
                }
            }
        }
    }
}
