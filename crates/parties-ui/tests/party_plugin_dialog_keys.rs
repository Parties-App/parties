//! The dialogs of a plugin that say more than the window has room for: what is
//! over their buttons scrolls, and the keyboard reaches all of it.

mod common;

use common::{Harness, close};
use parties_ui::{
    fixtures::{
        Pictures,
        party_plugins::{
            POKER, glass_plugin_channels, glass_plugin_not_added, glass_plugin_offered,
            glass_plugin_remove, glass_plugins,
        },
    },
    model::{PluginDialog, Prompt, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
    view_model::ShellModel,
};

const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
const LARGE: (u32, u32) = (1440, 900);
/// What scrolls over the buttons.
const SCROLL: &str = "prompt-scroll";
/// How far under the top of a dialog its title begins.
const TITLE_TOP: f32 = 24.0;
/// A word of which one fits a line of a dialog.
const WIDE: &str = "WWWWWWWWWWWWWWWWWWWW ";

fn channels() -> ShellState {
    glass_plugin_channels(&Pictures::none())
}

fn remove() -> ShellState {
    glass_plugin_remove(&Pictures::none())
}

fn offered() -> ShellState {
    glass_plugin_offered(&Pictures::none(), true)
}

fn not_added() -> ShellState {
    glass_plugin_not_added(&Pictures::none())
}

/// `state` with a name and words in its dialog that take many lines.
fn wordy(mut state: ShellState) -> ShellState {
    let (name, words) = (WIDE.repeat(6), WIDE.repeat(30));
    match &mut state.prompt {
        Some(Prompt::Plugin(PluginDialog::Channels(dialog))) => {
            dialog.name = name;
            dialog.elsewhere = true;
            dialog.channels = vec![dialog.channels[0].clone(); 8];
        }
        Some(Prompt::Plugin(PluginDialog::Remove(dialog))) => dialog.name = name,
        Some(Prompt::Plugin(PluginDialog::Add(dialog))) => {
            dialog.name = name;
            dialog.about = words;
        }
        Some(Prompt::Plugin(PluginDialog::NotAdded(dialog))) => {
            dialog.title = name;
            dialog.text = words;
        }
        _ => panic!("no dialog"),
    }
    state
}

/// A name and a maker of as many bytes as each may have, and eight abilities.
fn long_names() -> ShellState {
    let long = "W".repeat(128);
    let mut state = glass_plugin_offered(&Pictures::none(), false);
    let Some(Prompt::Plugin(PluginDialog::Add(offered))) = &mut state.prompt else {
        panic!("no question");
    };
    offered.name = long.clone();
    offered.about = offered.about.replace("Harbour Works", &long);
    assert!(offered.about.contains(&long));
    offered.abilities = vec![offered.abilities[0].clone(); 8];
    state
}

fn show(shell: &mut Harness, state: ShellState) {
    shell.model.apply(state);
    shell.pass();
    shell.pass();
}

/// The dialog as a key opens it.
fn opened(state: ShellState, size: (u32, u32)) -> Harness {
    let page = ShellModel::new(glass_plugins(&Pictures::none(), POKER));
    let mut shell = Harness::on_model_in(page, false, size);
    shell.key("Tab");
    show(&mut shell, state);
    shell
}

fn bottom(bounds: (f32, f32, f32, f32)) -> f32 {
    bounds.1 + bounds.3
}

/// Whether all of the element shows in what scrolls.
fn shows(shell: &mut Harness, id: &str) -> bool {
    let (place, view) = (shell.bounds(id), shell.bounds(SCROLL));
    place.1 >= view.1 - 0.5 && bottom(place) <= bottom(view) + 0.5
}

/// What Tab stops at from where the keyboard is, until it is there again.
fn stops(shell: &mut Harness) -> Vec<String> {
    let mut stops = vec![shell.focused().expect("the keyboard is in the dialog")];
    for _ in 0..40 {
        shell.key("Tab");
        let next = shell.focused().expect("the keyboard is in the dialog");
        if next == stops[0] {
            return stops;
        }
        stops.push(next);
    }
    panic!("Tab does not come round: {stops:?}");
}

fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..40 {
        if shell.focused().as_deref() == Some(id) {
            return;
        }
        shell.key("Tab");
    }
    panic!("Tab does not come to {id}");
}

/// The sentence that warns of a plugin is the last one of the question: whoever
/// wrote the plugin chose the names that push it out of view.
#[test]
fn the_keyboard_brings_the_warning_into_view() {
    let mut shell = opened(long_names(), SMALLEST);
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    assert!(!shows(&mut shell, "plugin-trust"));
    assert_eq!(
        stops(&mut shell),
        [
            "prompt-cancel",
            "prompt-accept",
            SCROLL,
            "plugin-offered-scroll",
        ]
    );
    tab_to(&mut shell, SCROLL);
    assert!(shell.ringed());
    shell.key("End");
    assert!(shows(&mut shell, "plugin-trust"));
    assert!(bottom(shell.bounds("plugin-trust")) <= shell.bounds("prompt-cancel").1);
    shell.key("Home");
    assert!(shows(&mut shell, "prompt-title"));
    assert!(!shows(&mut shell, "plugin-trust"));
    // And by the other keys.
    for (on, back) in [("ArrowDown", "ArrowUp"), ("PageDown", "PageUp")] {
        for _ in 0..20 {
            shell.key(on);
        }
        assert!(shows(&mut shell, "plugin-trust"), "{on}");
        for _ in 0..20 {
            shell.key(back);
        }
        assert!(shows(&mut shell, "prompt-title"), "{back}");
    }
}

/// The abilities scroll in what scrolls: each has the keys while it has the
/// keyboard, and the other stays where it is.
#[test]
fn the_abilities_and_what_is_around_them_scroll_by_their_own_keys() {
    let mut shell = opened(long_names(), SMALLEST);
    let first = "plugin-offered-may-0";
    tab_to(&mut shell, "plugin-offered-scroll");
    let (title, ability) = (shell.bounds("prompt-title").1, shell.bounds(first).1);
    shell.key("End");
    assert!(close(shell.bounds("prompt-title").1, title));
    assert!(shell.bounds(first).1 < ability - 50.0);
    let last = bottom(shell.bounds("plugin-offered-may-7"));
    assert!(last <= bottom(shell.bounds("plugin-offered-scroll")) + 0.5);
    shell.key("Home");
    assert!(close(shell.bounds(first).1, ability));
    tab_to(&mut shell, SCROLL);
    shell.key("Home");
    let inside = shell.bounds(first).1 - shell.bounds("plugin-offered-scroll").1;
    let title = shell.bounds("prompt-title").1;
    shell.key("End");
    assert!(shell.bounds("prompt-title").1 < title);
    let still = shell.bounds(first).1 - shell.bounds("plugin-offered-scroll").1;
    assert!(close(inside, still));
}

#[test]
fn the_end_of_long_words_is_reached_by_the_keyboard() {
    for (state, last) in [(offered(), "plugin-trust"), (not_added(), "prompt-body")] {
        let mut shell = opened(wordy(state), SMALLEST);
        assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
        assert!(!shows(&mut shell, last), "{last}");
        tab_to(&mut shell, SCROLL);
        shell.key("End");
        let (content, view) = (shell.bounds(last), shell.bounds(SCROLL));
        assert!(bottom(content) <= bottom(view) + 0.5, "{last}");
    }
}

/// One that the mouse opened shows the keyboard nowhere, and the first Tab
/// brings it to the way out.
#[test]
fn the_first_tab_goes_to_the_way_out() {
    for state in [long_names(), wordy(not_added())] {
        let mut shell = Harness::on_model_in(ShellModel::new(state), false, SMALLEST);
        assert_eq!(shell.focused(), None);
        shell.key("Tab");
        assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    }
}

/// Where all of it shows, Tab goes from control to control as in any dialog.
#[test]
fn a_dialog_that_shows_all_it_says_has_no_stop_more() {
    let dialogs = [channels(), remove(), offered(), not_added()];
    // With names as long as these the two have room for all as well.
    for state in dialogs
        .into_iter()
        .chain([wordy(channels()), wordy(remove())])
    {
        for size in [LARGE, SMALLEST] {
            let mut shell = opened(state.clone(), size);
            let stops = stops(&mut shell);
            assert!(!stops.contains(&SCROLL.to_owned()), "{size:?} {stops:?}");
        }
    }
}

/// Nothing of the dialog before is left in the one that follows it.
#[test]
fn the_dialog_that_follows_begins_at_its_top() {
    let mut shell = opened(wordy(offered()), SMALLEST);
    tab_to(&mut shell, SCROLL);
    shell.key("End");
    show(&mut shell, wordy(not_added()));
    assert!(close(
        shell.bounds("prompt-title").1 - shell.bounds(SCROLL).1,
        TITLE_TOP
    ));
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    show(&mut shell, not_added());
    assert!(!stops(&mut shell).contains(&SCROLL.to_owned()));
}

/// The window may get large enough while the keyboard scrolls.
#[test]
fn the_keyboard_is_not_lost_when_there_is_room_again() {
    let mut shell = opened(long_names(), SMALLEST);
    tab_to(&mut shell, SCROLL);
    shell.tree.resize(LARGE.0, LARGE.1);
    shell.pass();
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some(SCROLL));
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("plugin-offered-scroll"));
    assert!(!stops(&mut shell).contains(&SCROLL.to_owned()));
}

#[cfg(feature = "mcp")]
#[test]
fn what_scrolls_is_called_by_the_title() {
    let mut shell = opened(long_names(), SMALLEST);
    let title = shell.text("prompt-title");
    let scroll = shell.tree.get_element_by_id_mut(SCROLL).expect("a part");
    assert_eq!(
        scroll.description("a11y_name").as_deref(),
        Some(title.as_str())
    );
}
