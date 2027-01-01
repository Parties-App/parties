//! Headless tests of adding a plugin from a file: the button in the head of the
//! page, what is on its way over both cards, and the two dialogs.

mod common;

use std::sync::{Arc, Mutex};

use common::{Harness, audit, close};
use parties_ui::{
    Command, ShellModel,
    commands::PluginCommand,
    fixtures::{
        Pictures, glass_party_settings,
        party_plugins::{
            POKER, edit, glass_plugin_not_added, glass_plugin_offered, glass_plugin_on_its_way,
            glass_plugins, glass_plugins_of_a_manager,
        },
    },
    model::{
        AddNext, AddNumber, PartySettingsPage, PluginDialog, PluginStep, PluginsOffer,
        PluginsState, Press, Prompt, ShellState,
    },
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
const ADD: &str = "plugins-add-from-file";
/// The number of what the fixtures add.
const NUMBER: AddNumber = AddNumber(1);

fn page() -> ShellState {
    glass_plugins(&Pictures::none(), POKER)
}

fn on_its_way(step: PluginStep) -> ShellState {
    glass_plugin_on_its_way(&Pictures::none(), step)
}

fn offered(is_update: bool) -> ShellState {
    glass_plugin_offered(&Pictures::none(), is_update)
}

fn not_added(next: AddNext) -> ShellState {
    let mut state = glass_plugin_not_added(&Pictures::none());
    if let Some(Prompt::Plugin(PluginDialog::NotAdded(failed))) = &mut state.prompt {
        failed.next = next;
    }
    state
}

/// A window that writes down what it is asked for, and does none of it.
fn listening(state: ShellState) -> (Harness, Arc<Mutex<Vec<Command>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let model = ShellModel::with_handler(
        state,
        Arc::new(move |_: &ShellModel, command| log.lock().unwrap().push(command)),
    );
    (Harness::on_model(model, false), asked)
}

fn taken(asked: &Mutex<Vec<Command>>) -> Vec<Command> {
    std::mem::take(&mut asked.lock().unwrap())
}

fn show(shell: &mut Harness, state: ShellState) {
    shell.model.apply(state);
    shell.pass();
    shell.pass();
}

fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..80 {
        if shell.focused().as_deref() == Some(id) {
            return;
        }
        shell.key("Tab");
    }
    panic!("Tab does not come to {id}");
}

fn texts(shell: &Harness) -> Vec<String> {
    let nodes = audit::nodes(&shell.tree).into_iter();
    nodes.filter_map(|node| node.text).collect()
}

fn right((x, _, width, _): (f32, f32, f32, f32)) -> f32 {
    x + width
}

fn bottom((_, y, _, height): (f32, f32, f32, f32)) -> f32 {
    y + height
}

// --- The button ---

#[test]
fn the_button_is_in_the_head_of_the_page_for_the_owner() {
    for size in [(1440, 900), SMALLEST] {
        let model = ShellModel::new(page());
        let mut shell = Harness::on_model_in(model, false, size);
        let button = shell.bounds(ADD);
        let (title, card) = (
            shell.bounds("party-settings-title"),
            shell.bounds("plugin-detail"),
        );
        assert_eq!(button.3, 36.0);
        assert!(close(right(button), right(card)), "{size:?}: {button:?}");
        assert!(bottom(button) < card.1 && button.1 >= title.1, "{size:?}");
        assert!(texts(&shell).contains(&"Add from a file".to_owned()));
    }
    let manager = glass_plugins_of_a_manager(&Pictures::none());
    assert!(!Harness::with(manager).exists(ADD));
    let members = glass_party_settings(&Pictures::none(), PartySettingsPage::Members);
    assert!(!Harness::with(members).exists(ADD));
}

#[test]
fn the_button_keeps_its_words_while_it_does_nothing() {
    for (adds, asks) in [(Press::Acts, 1), (Press::Waits, 0), (Press::Rests, 0)] {
        let mut state = page();
        edit(&mut state, |page| page.adds = adds);
        let (mut shell, asked) = listening(state);
        shell.click(ADD);
        let commands = vec![Command::Plugins(PluginCommand::AddFromFile); asks];
        assert_eq!(taken(&asked), commands, "{adds:?}");
        assert_eq!(shell.has_class(ADD, "inert"), asks == 0, "{adds:?}");
        assert!(texts(&shell).contains(&"Add from a file".to_owned()));
    }
}

// --- On its way ---

#[test]
fn what_is_on_its_way_stands_over_everything() {
    let mut state = on_its_way(PluginStep::Sending(40));
    edit(&mut state, |page| {
        page.all_off = PluginsOffer::Offered;
        page.nobody_may = PluginsOffer::Offered;
    });
    let mut shell = Harness::with(state);
    let notice = shell.bounds("plugin-adding");
    let all_off = shell.bounds("plugins-all-off");
    let (list, detail) = (shell.bounds("plugins-list"), shell.bounds("plugin-detail"));
    assert!(close(notice.0, list.0) && close(right(notice), right(detail)));
    assert!(close(all_off.1, bottom(notice) + 8.0));
    let nobody_may = shell.bounds("plugins-nobody-may");
    assert!(close(nobody_may.1, bottom(all_off) + 8.0));

    let name = shell.bounds("plugin-adding-name");
    let step = shell.bounds("plugin-adding-step");
    let line = shell.bounds("plugin-adding-line");
    let stop = shell.bounds("plugin-adding-stop");
    assert!(close(name.0, notice.0 + 16.0) && close(name.1, notice.1 + 12.0));
    assert!(close(step.1, bottom(name) + 4.0));
    assert!(close(line.1, bottom(step) + 8.0));
    assert!(close(right(line), stop.0 - 12.0));
    assert!(close(right(stop), right(notice) - 16.0) && stop.3 == 34.0);
    assert_eq!(shell.text("plugin-adding-name"), "Sketch Together");
    assert!(texts(&shell).contains(&"Sending, 40%".to_owned()));
}

#[test]
fn each_step_has_its_words_its_line_and_its_stop() {
    for (step, words, has_line, stops) in [
        (PluginStep::Reading, "Reading the file", false, true),
        (PluginStep::Sending(7), "Sending, 7%", true, true),
        (PluginStep::Checking, "Checking", true, false),
    ] {
        let (mut shell, asked) = listening(on_its_way(step));
        assert!(texts(&shell).contains(&words.to_owned()), "{step:?}");
        assert_eq!(shell.exists("plugin-adding-line"), has_line, "{step:?}");
        assert_eq!(shell.exists("plugin-adding-stop"), stops, "{step:?}");
        if stops {
            shell.click("plugin-adding-stop");
            let stop = PluginCommand::StopAdding(NUMBER);
            assert_eq!(taken(&asked), [Command::Plugins(stop)]);
        }
    }
    // Also when the list did not come.
    let mut state = on_its_way(PluginStep::Checking);
    edit(&mut state, |page| page.state = PluginsState::Failed);
    let mut shell = Harness::with(state);
    assert!(shell.exists("plugins-failed") && shell.exists("plugin-adding"));
}

// --- The dialogs ---

#[test]
fn the_question_asks_for_the_file_it_shows() {
    for (is_update, title, label) in [
        (false, "Add Sketch Together?", "Approve and add"),
        (true, "Update Quiz Night?", "Approve and update"),
    ] {
        let (mut shell, asked) = listening(offered(is_update));
        assert_eq!(shell.text("prompt-title"), title);
        let said = texts(&shell);
        for text in [
            label,
            "It will be able to",
            "It runs on this server. Add only what you trust.",
            "Cancel",
        ] {
            assert!(said.iter().any(|one| one == text), "{text}");
        }
        assert_eq!(said.iter().any(|one| one == "New"), is_update);
        assert_eq!(shell.bounds("prompt").2, 516.0);
        shell.click("prompt-accept");
        shell.click("prompt-cancel");
        let approve = PluginCommand::ApproveFile(NUMBER);
        assert_eq!(
            taken(&asked),
            [Command::Plugins(approve), Command::CancelPrompt]
        );
    }
    let mut state = offered(false);
    if let Some(Prompt::Plugin(PluginDialog::Add(offered))) = &mut state.prompt {
        offered.approves = false;
    }
    let (mut shell, asked) = listening(state);
    shell.click("prompt-accept");
    assert_eq!(taken(&asked), []);
    assert!(shell.has_class("prompt-accept", "inert"));
}

#[test]
fn a_plugin_that_asks_for_nothing_says_so() {
    let mut state = offered(false);
    if let Some(Prompt::Plugin(PluginDialog::Add(offered))) = &mut state.prompt {
        offered.abilities.clear();
    }
    let mut shell = Harness::with(state);
    assert!(shell.exists("plugin-offered-nothing"));
}

#[test]
fn each_failure_has_the_buttons_that_help() {
    let again = PluginCommand::AddAgain(NUMBER);
    let another = PluginCommand::ChooseAnotherFile(NUMBER);
    let (add_again, choose) = ("plugin-add-again", "plugin-choose-another");
    for (next, button, command) in [
        (AddNext::Nothing, None, None),
        (AddNext::AnotherFile, Some(choose), Some(another)),
        (AddNext::Again(Press::Acts), Some(add_again), Some(again)),
        (AddNext::Again(Press::Rests), Some(add_again), None),
    ] {
        let (mut shell, asked) = listening(not_added(next));
        assert_eq!(shell.text("prompt-title"), "This file cannot be added");
        for id in [add_again, choose] {
            assert_eq!(shell.exists(id), button == Some(id), "{next:?} {id}");
        }
        if let Some(button) = button {
            shell.click(button);
            let command = command.map(Command::Plugins);
            assert_eq!(taken(&asked), Vec::from_iter(command), "{next:?}");
        }
        shell.click("prompt-cancel");
        assert_eq!(taken(&asked), [Command::CancelPrompt]);
    }
}

/// As many abilities as one may have, each with much to say: they scroll, and
/// the buttons stay where they are.
#[test]
fn the_buttons_are_in_the_smallest_window_whatever_is_asked_for() {
    let mut state = offered(true);
    if let Some(Prompt::Plugin(PluginDialog::Add(offered))) = &mut state.prompt {
        let one = offered.abilities[0].clone();
        offered.abilities = vec![one; 38];
        offered.abilities[0].means = "a-long-host-name.example.org, ".repeat(40);
    }
    let model = ShellModel::new(state);
    let mut shell = Harness::on_model_in(model, false, SMALLEST);
    let dialog = shell.bounds("prompt");
    assert!(dialog.1 >= 0.0 && bottom(dialog) <= SMALLEST.1 as f32);
    for button in ["prompt-cancel", "prompt-accept"] {
        assert!(bottom(shell.bounds(button)) <= bottom(dialog), "{button}");
    }
    assert!(close(shell.bounds("plugin-offered-may").3, 288.0));
    // The keyboard scrolls them.
    tab_to(&mut shell, "plugin-offered-scroll");
    let before = shell.bounds("plugin-offered-may-0").1;
    shell.key("PageDown");
    shell.pass();
    assert!(shell.bounds("plugin-offered-may-0").1 < before - 100.0);
    assert!(bottom(shell.bounds("prompt-accept")) <= bottom(dialog));
}

// --- The keyboard ---

#[test]
fn after_each_dialog_the_keyboard_is_on_the_button_again() {
    let dialogs = [
        offered(false),
        not_added(AddNext::AnotherFile),
        not_added(AddNext::Again(Press::Acts)),
    ];
    for dialog in dialogs {
        let (mut shell, asked) = listening(page());
        tab_to(&mut shell, ADD);
        shell.key("Enter");
        let add = Command::Plugins(PluginCommand::AddFromFile);
        assert_eq!(taken(&asked), [add]);
        // While the dialog of the system is open, and the file is read.
        let mut waits = page();
        edit(&mut waits, |page| page.adds = Press::Waits);
        show(&mut shell, waits);
        assert_eq!(shell.focused().as_deref(), Some(ADD));
        show(&mut shell, dialog);
        assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
        shell.key("Escape");
        assert_eq!(taken(&asked), [Command::CancelPrompt]);
        show(&mut shell, page());
        assert_eq!(shell.focused().as_deref(), Some(ADD));
    }
}

/// "Stop" goes when it was pressed, and when it can do nothing any more: who
/// was on it goes on from the button.
#[test]
fn the_keyboard_does_not_go_with_stop() {
    for after in [page(), on_its_way(PluginStep::Checking)] {
        let (mut shell, _) = listening(on_its_way(PluginStep::Sending(40)));
        tab_to(&mut shell, "plugin-adding-stop");
        // A percent more takes it from nobody.
        show(&mut shell, on_its_way(PluginStep::Sending(41)));
        assert_eq!(shell.focused().as_deref(), Some("plugin-adding-stop"));
        show(&mut shell, after);
        assert_eq!(shell.focused().as_deref(), Some(ADD));
    }
    // A dialog came in its place: it has the keyboard first.
    let (mut shell, _) = listening(on_its_way(PluginStep::Sending(40)));
    tab_to(&mut shell, "plugin-adding-stop");
    shell.key("Enter");
    show(&mut shell, not_added(AddNext::AnotherFile));
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    show(&mut shell, page());
    assert_eq!(shell.focused().as_deref(), Some(ADD));
    // And nobody gets it who did not have it.
    let (mut shell, _) = listening(on_its_way(PluginStep::Sending(40)));
    show(&mut shell, page());
    assert_eq!(shell.focused(), None);
}

/// Each step is announced as it begins, and the percents are not.
#[cfg(feature = "mcp")]
#[test]
fn a_step_is_announced_once() {
    let told = |step, id: &str, what: &str| {
        let mut shell = Harness::with(on_its_way(step));
        let element = shell.tree.get_element_by_id_mut(id);
        element.expect("an element").description(what)
    };
    let names = [
        PluginStep::Reading,
        PluginStep::Sending(3),
        PluginStep::Sending(60),
        PluginStep::Checking,
    ]
    .map(|step| {
        let live = told(step, "plugin-adding-step", "a11y_live");
        assert_eq!(live.as_deref(), Some("polite"));
        told(step, "plugin-adding-step", "a11y_name").expect("a name")
    });
    assert_eq!(
        names,
        ["Reading the file", "Sending", "Sending", "Checking"]
    );
    let role = told(PluginStep::Reading, "plugin-adding", "a11y_role");
    assert_eq!(role.as_deref(), Some("status"));
    let mut shell = Harness::with(on_its_way(PluginStep::Checking));
    let button = shell.tree.get_element_by_id_mut(ADD).expect("the button");
    assert_eq!(button.description("a11y_disabled").as_deref(), Some("true"));
}
