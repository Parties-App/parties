//! Headless tests of the page of the plugins: its two cards, what is said on
//! them, and its dialogs.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Harness, audit, close};
use parties_ui::{
    Command, ShellModel,
    commands::PluginCommand,
    fixtures::{
        Pictures, ROOM_QUIET_FOCUS, glass_party_settings,
        party_plugins::{
            POKER, QUIZ_NIGHT, WORD_DUEL, edit, glass_no_plugins, glass_plugin_channels,
            glass_plugin_remove, glass_plugins, glass_plugins_all_off, glass_plugins_of_a_manager,
        },
    },
    model::{
        AbilitySign, AdminChannel, PartyPlugins, PartySettingsPage, PluginAbility, PluginChannel,
        PluginDialog, PluginHead, PluginsOffer, PluginsState, Press, Prompt, RoomId, ShellState,
    },
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);

fn page(chosen: &str) -> ShellState {
    glass_plugins(&Pictures::none(), chosen)
}

fn with(change: impl FnOnce(&mut PartyPlugins)) -> ShellState {
    let mut state = page(POKER);
    edit(&mut state, change);
    state
}

fn at((width, height): (u32, u32), state: ShellState) -> Harness {
    Harness::on_model_in(ShellModel::new(state), false, (width, height))
}

fn plugins(shell: &Harness) -> PartyPlugins {
    PartyPlugins::clone(&shell.model.snapshot().party_admin.plugins)
}

fn chosen(shell: &Harness) -> Option<String> {
    plugins(shell).chosen.map(|chosen| chosen.id)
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

fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..80 {
        if shell.focused().as_deref() == Some(id) {
            return;
        }
        shell.key("Tab");
    }
    panic!("Tab does not come to {id}");
}

/// Every text on show.
fn texts(shell: &Harness) -> Vec<String> {
    let nodes = audit::nodes(&shell.tree).into_iter();
    nodes.filter_map(|node| node.text).collect()
}

// --- The list ---

#[test]
fn a_row_shows_its_plugin() {
    let mut shell = Harness::with(page(POKER));
    assert!(shell.has_class("plugin-row-0", "current"));
    assert_eq!(shell.text("plugin-title"), "Poker");
    shell.click("plugin-row-1");
    assert_eq!(chosen(&shell).as_deref(), Some(WORD_DUEL));
    assert_eq!(shell.text("plugin-title"), "Word Duel");
    assert!(shell.has_class("plugin-row-1", "current"));
    assert!(!shell.has_class("plugin-row-0", "current"));
    assert!(shell.exists("plugin-notice-0"));
}

#[test]
fn up_and_down_choose_and_tab_goes_to_the_detail() {
    let mut shell = Harness::with(page(POKER));
    tab_to(&mut shell, "plugin-row-0");
    shell.key("ArrowDown");
    assert_eq!(shell.focused().as_deref(), Some("plugin-row-1"));
    assert_eq!(chosen(&shell).as_deref(), Some(WORD_DUEL));
    shell.key("ArrowDown");
    assert_eq!(chosen(&shell).as_deref(), Some(QUIZ_NIGHT));
    shell.key("ArrowUp");
    assert_eq!(shell.focused().as_deref(), Some("plugin-row-1"));
    assert_eq!(chosen(&shell).as_deref(), Some(WORD_DUEL));
    // The row keeps the keyboard, and the next stop is the detail.
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("plugin-switch"));
}

#[test]
fn both_cards_are_as_high_as_the_page_and_scroll_by_themselves() {
    let many = with(|page| {
        let row = page.rows[0].clone();
        page.rows = (0..32)
            .map(|n| {
                let mut row = row.clone();
                row.id = format!("org.example.n{n}");
                row
            })
            .collect();
        page.chosen.as_mut().expect("a plugin").id = "org.example.n0".to_owned();
    });
    for size in [(1440, 900), (1280, 672), SMALLEST] {
        let mut shell = at(size, many.clone());
        let list = shell.bounds("plugins-list");
        let detail = shell.bounds("plugin-detail");
        assert!(
            close(list.1, detail.1) && close(list.3, detail.3),
            "{size:?}"
        );
        assert!(close(list.1 + list.3, size.1 as f32 - 12.0), "{size:?}");
        assert!(close(detail.0, list.0 + list.2 + 12.0));
        assert!(close(detail.0 + detail.2, size.0 as f32 - 12.0));
        let wide = if size == SMALLEST { 220.0 } else { 300.0 };
        assert_eq!(list.2, wide, "{size:?}");
        assert!(detail.2 >= 480.0, "{size:?}: {}", detail.2);
        let title = shell.bounds("plugin-title");
        assert!(shell.bounds("plugin-row-31").1 > list.1 + list.3);
        // The keyboard brings the last row into view; the detail stays.
        tab_to(&mut shell, "plugin-row-0");
        shell.key("ArrowUp");
        if shell.focused().as_deref() != Some("plugin-row-31") {
            for _ in 0..32 {
                shell.key("ArrowDown");
            }
        }
        shell.pass();
        let last = shell.focused().expect("a row");
        let row = shell.bounds(&last);
        assert!(row.1 + row.3 <= list.1 + list.3 + 0.5, "{size:?}: {last}");
        assert_eq!(shell.bounds("plugin-title").1, title.1);
    }
}

/// As many addresses and commands as nobody can take in: all of them are said,
/// and what stands under them is a scroll away.
#[test]
fn many_addresses_and_commands_are_said_in_full() {
    let hosts: Vec<_> = (0..32)
        .map(|n| format!("a-server-with-a-long-name-{n}.example.org"))
        .collect();
    let commands: Vec<_> = (0..20)
        .map(|n| format!("/command-with-a-name-{n}"))
        .collect();
    let ability = |sign, what: &str, means: &[String]| PluginAbility {
        sign,
        what: what.to_owned(),
        means: means.join(", "),
        is_new: true,
    };
    let state = with(|page| {
        page.chosen.as_mut().expect("a plugin").abilities = Some(vec![
            ability(AbilitySign::Internet, "Reach the internet", &hosts),
            ability(AbilitySign::Commands, "Add commands", &commands),
        ]);
    });
    for size in [(1440, 900), (1280, 672), SMALLEST] {
        let mut shell = at(size, state.clone());
        let detail = shell.bounds("plugin-detail");
        let (first, second) = (shell.bounds("plugin-may-0"), shell.bounds("plugin-may-1"));
        for row in [first, second] {
            assert!(row.0 >= detail.0 && row.0 + row.2 <= detail.0 + detail.2);
        }
        // Several lines, and nothing drawn over what comes next.
        assert!(first.3 > 80.0, "{size:?}: {first:?}");
        assert!(second.1 >= first.1 + first.3, "{size:?}");
        let channels = shell.bounds("plugin-channels");
        assert!(channels.1 >= second.1 + second.3, "{size:?}");
        tab_to(&mut shell, "plugin-remove");
        shell.pass();
        let remove = shell.bounds("plugin-remove");
        assert!(remove.1 + remove.3 <= detail.1 + detail.3 + 0.5, "{size:?}");
    }
}

// --- Before there is a list, and without plugins ---

#[test]
fn loading_is_said_only_after_a_while() {
    let mut shell = Harness::with(with(|page| *page = PartyPlugins::default()));
    assert!(shell.exists("plugins-list") && !shell.exists("plugins-loading"));
    assert!(!shell.exists("plugins-none") && !shell.exists("plugins-choose"));
    let later = Instant::now() + Duration::from_millis(600);
    shell.tree.tick_timers_at(later);
    shell.pass();
    assert!(shell.exists("plugins-loading"));
}

#[test]
fn a_list_that_did_not_come_can_be_tried_again() {
    let mut shell = Harness::with(with(|page| page.state = PluginsState::Failed));
    let said = shell.text("plugins-failed-text");
    assert_eq!(said, "Could not load the plugins.");
    assert!(!shell.exists("plugins-list") && !shell.exists("plugin-detail"));
    shell.click("plugins-retry");
    assert!(shell.exists("plugins-list"));
}

#[test]
fn without_plugins_the_page_says_who_adds_one() {
    let mut shell = Harness::with(glass_no_plugins(&Pictures::none()));
    let said = shell.text("plugins-none");
    assert_eq!(said, "Nothing yet. Add one from a file.");
    let mut state = glass_no_plugins(&Pictures::none());
    edit(&mut state, |page| page.is_owner = false);
    let mut shell = Harness::with(state);
    let said = shell.text("plugins-none");
    assert_eq!(
        said,
        "Nothing yet. Adding plugins is for the owner of the party."
    );
}

// --- The detail ---

#[test]
fn the_switch_turns_the_plugin_and_waits_while_that_is_under_way() {
    let mut shell = Harness::with(page(POKER));
    shell.click("plugin-switch");
    let off = PluginHead::Switch {
        on: false,
        press: Press::Acts,
    };
    let head = |shell: &Harness| plugins(shell).chosen.expect("a plugin").head;
    assert_eq!(head(&shell), off);
    assert!(!shell.has_class("plugin-switch", "on"));

    for press in [Press::Waits, Press::Rests] {
        let on = true;
        let state = with(|page| {
            page.chosen.as_mut().expect("a plugin").head = PluginHead::Switch { on, press };
        });
        let (mut shell, asked) = listening(state);
        shell.click("plugin-switch");
        shell.click("plugin-switch");
        assert_eq!(*asked.lock().unwrap(), [], "{press:?}");
    }
}

/// Each control of the page asks for one thing, and for the right one.
#[test]
fn every_control_asks_for_what_it_says() {
    let plugin = POKER.to_owned();
    let on = false;
    let of_poker = [
        ("plugin-switch", PluginCommand::Turn { plugin, on }),
        (
            "plugin-channels",
            PluginCommand::ChooseChannels(POKER.to_owned()),
        ),
        ("plugin-remove", PluginCommand::AskRemove(POKER.to_owned())),
    ];
    for (id, command) in of_poker {
        let (mut shell, asked) = listening(page(POKER));
        shell.click(id);
        assert_eq!(*asked.lock().unwrap(), [Command::Plugins(command)], "{id}");
    }
    let offers = with(|page| {
        page.all_off = PluginsOffer::Offered;
        page.nobody_may = PluginsOffer::Offered;
    });
    let over_both = [
        ("plugins-leave-off", PluginCommand::LeaveRestOff),
        ("plugins-allow-everybody", PluginCommand::AllowEverybody),
    ];
    for (id, command) in over_both {
        let (mut shell, asked) = listening(offers.clone());
        shell.click(id);
        assert_eq!(*asked.lock().unwrap(), [Command::Plugins(command)], "{id}");
    }
}

/// The button carries what stands on the page, and its label says whether
/// the plugin starts by it.
#[test]
fn approving_asks_for_what_stands_there() {
    for turns_on in [true, false] {
        let mut state = page(QUIZ_NIGHT);
        let mut shown = None;
        edit(&mut state, |page| {
            let chosen = page.chosen.as_mut().expect("a plugin");
            if let PluginHead::Approve {
                approval,
                turns_on: starts,
                ..
            } = &mut chosen.head
            {
                approval.sha512 = vec![7; 64];
                *starts = turns_on;
                shown = Some(approval.clone());
            }
        });
        let approval = shown.expect("it waits for approval");
        let (mut shell, asked) = listening(state);
        let label = if turns_on {
            "Approve and turn on"
        } else {
            "Approve"
        };
        assert!(texts(&shell).iter().any(|text| text == label));
        assert!(!shell.exists("plugin-switch"));
        shell.click("plugin-approve");
        let command = PluginCommand::Approve { approval, turns_on };
        assert_eq!(*asked.lock().unwrap(), [Command::Plugins(command)]);
    }
}

#[test]
fn what_concerns_all_stands_over_both_cards() {
    let mut shell = Harness::with(with(|page| {
        page.all_off = PluginsOffer::Offered;
        page.nobody_may = PluginsOffer::Said;
    }));
    let all_off = shell.bounds("plugins-all-off");
    let nobody = shell.bounds("plugins-nobody-may");
    let list = shell.bounds("plugins-list");
    let detail = shell.bounds("plugin-detail");
    assert!(close(all_off.0, list.0) && close(nobody.0, list.0));
    assert!(close(all_off.0 + all_off.2, detail.0 + detail.2));
    assert!(close(nobody.1, all_off.1 + all_off.3 + 8.0));
    assert!(close(list.1, nobody.1 + nobody.3 + 12.0));
    // Said without a button to somebody who cannot change roles.
    assert!(!shell.exists("plugins-allow-everybody"));
    shell.click("plugins-leave-off");
    assert!(!shell.exists("plugins-all-off"));

    let (mut shell, asked) = listening(with(|page| {
        page.all_off = PluginsOffer::UnderWay;
        page.nobody_may = PluginsOffer::UnderWay;
    }));
    shell.click("plugins-leave-off");
    shell.click("plugins-allow-everybody");
    assert_eq!(*asked.lock().unwrap(), []);
}

#[test]
fn a_manager_is_told_what_is_for_the_owner() {
    let mut shell = Harness::with(glass_plugins_of_a_manager(&Pictures::none()));
    assert!(shell.exists("plugins-manage-only"));
    assert!(shell.exists("plugin-switch") && shell.exists("plugin-channels"));
    assert!(!shell.exists("plugin-remove"));
    let mut shell = Harness::with(page(POKER));
    assert!(!shell.exists("plugins-manage-only") && shell.exists("plugin-remove"));
}

/// What the second half of the page brings is not there yet, and neither is a
/// heading over nothing.
#[test]
fn nothing_is_drawn_that_cannot_be_done() {
    let none = Pictures::none();
    for state in [page(POKER), page(WORD_DUEL), glass_plugins_all_off(&none)] {
        let shell = Harness::with(state);
        for text in texts(&shell) {
            let missing = ["Settings", "Add from a file", "Comes with the server"];
            assert!(!missing.contains(&text.as_str()), "{text}");
        }
    }
}

// --- The dialogs ---

fn switches(shell: &Harness) -> Vec<bool> {
    match shell.model.snapshot().prompt {
        Some(Prompt::Plugin(PluginDialog::Channels(dialog))) => {
            dialog.channels.iter().map(|row| row.on).collect()
        }
        other => panic!("another dialog: {other:?}"),
    }
}

#[test]
fn the_keyboard_opens_the_channels_switches_one_and_comes_back() {
    let mut shell = Harness::with(page(POKER));
    tab_to(&mut shell, "plugin-channels");
    shell.key("Enter");
    assert_eq!(switches(&shell), [true, true, false]);
    let quiet = format!("plugin-channel-{}", ROOM_QUIET_FOCUS.0);
    tab_to(&mut shell, "plugin-channel-1");
    shell.key("ArrowDown");
    shell.key("ArrowDown");
    assert_eq!(shell.focused(), Some(quiet.clone()));
    shell.key(" ");
    assert_eq!(switches(&shell), [true, true, true]);
    assert!(shell.has_class(&quiet, "on"));
    tab_to(&mut shell, "plugin-channels-done");
    shell.key("Enter");
    shell.pass();
    assert_eq!(shell.model.snapshot().prompt, None);
    assert_eq!(shell.focused().as_deref(), Some("plugin-channels"));
}

#[test]
fn many_channels_scroll_in_their_dialog() {
    let mut state = glass_plugin_channels(&Pictures::none());
    if let Some(Prompt::Plugin(PluginDialog::Channels(dialog))) = &mut state.prompt {
        dialog.channels = (1..=500)
            .map(|id| PluginChannel {
                channel: AdminChannel::Voice(RoomId(id)),
                name: format!("Room {id}"),
                on: id % 2 == 0,
            })
            .collect();
    }
    let mut shell = at(SMALLEST, state);
    let done = shell.bounds("plugin-channels-done");
    let dialog = shell.bounds("prompt");
    assert!(dialog.1 >= 0.0 && dialog.1 + dialog.3 <= SMALLEST.1 as f32);
    assert!(done.1 + done.3 <= dialog.1 + dialog.3);
    assert_eq!(shell.bounds("plugin-channel-list").3, 8.0 * 44.0);
    assert!(shell.exists("plugin-channels-elsewhere"));
}

#[test]
fn a_dialog_without_channels_says_so() {
    let mut state = glass_plugin_channels(&Pictures::none());
    if let Some(Prompt::Plugin(PluginDialog::Channels(dialog))) = &mut state.prompt {
        dialog.channels.clear();
        dialog.elsewhere = false;
    }
    let mut shell = Harness::with(state);
    let none = "In no channel".to_owned();
    assert!(texts(&shell).contains(&none) && !shell.exists("plugin-channels-elsewhere"));
    assert!(shell.bounds("plugin-channel-list").3 >= 44.0);
}

#[test]
fn the_question_keeps_the_files_unless_switched_and_waits_for_the_answer() {
    let mut shell = Harness::with(glass_plugin_remove(&Pictures::none()));
    let keeps = |shell: &Harness| match shell.model.snapshot().prompt {
        Some(Prompt::Plugin(PluginDialog::Remove(removal))) => removal.keep_files,
        other => panic!("another dialog: {other:?}"),
    };
    assert!(keeps(&shell) && shell.has_class("plugin-keep-files", "on"));
    shell.click("plugin-keep-files");
    assert!(!keeps(&shell));

    let mut state = glass_plugin_remove(&Pictures::none());
    if let Some(Prompt::Plugin(PluginDialog::Remove(removal))) = &mut state.prompt {
        removal.removing = true;
    }
    let (mut shell, asked) = listening(state);
    shell.click("prompt-accept");
    shell.click("plugin-keep-files");
    assert_eq!(*asked.lock().unwrap(), []);
    // The way out is there all the while.
    shell.click("prompt-cancel");
    assert_eq!(*asked.lock().unwrap(), [Command::CancelPrompt]);
}

#[test]
fn after_a_removal_by_keyboard_the_next_plugin_has_the_keyboard() {
    let mut shell = Harness::with(page(POKER));
    tab_to(&mut shell, "plugin-remove");
    shell.key("Enter");
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    tab_to(&mut shell, "prompt-accept");
    shell.key("Enter");
    shell.pass();
    shell.pass();
    assert_eq!(chosen(&shell).as_deref(), Some(WORD_DUEL));
    assert_eq!(shell.focused().as_deref(), Some("plugin-row-0"));
    assert_eq!(shell.text("plugin-title"), "Word Duel");

    // Left without removing, it is where it was opened from.
    tab_to(&mut shell, "plugin-remove");
    shell.key("Enter");
    shell.key("Escape");
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some("plugin-remove"));
}

/// What a program is told of the controls: what they are, what they are
/// called and how they stand. The toolkit keeps it only for its tools.
#[cfg(feature = "mcp")]
#[test]
fn a_program_can_tell_what_everything_is() {
    let told = |shell: &mut Harness, id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id);
        element.expect("an element").description(what)
    };
    let mut shell = Harness::with(page(POKER));
    let name = told(&mut shell, "plugin-switch", "a11y_name");
    assert_eq!(name.as_deref(), Some("Poker, on"));
    for (id, role) in [
        ("plugin-switch", "switch"),
        ("plugin-row-0", "option"),
        ("plugin-row-1", "option"),
    ] {
        let is = told(&mut shell, id, "a11y_role");
        assert_eq!(is.as_deref(), Some(role), "{id}");
    }
    let mut shell = Harness::with(page(WORD_DUEL));
    let role = told(&mut shell, "plugin-notice-0", "a11y_role");
    assert_eq!(role.as_deref(), Some("alert"));
}

/// The entry is there for whom the page is for, and the others are without a
/// gap where it would be.
#[test]
fn the_entry_stands_after_the_members() {
    let none = Pictures::none();
    let mut state = glass_party_settings(&none, PartySettingsPage::Overview);
    let mut shell = Harness::with(state.clone());
    let members = shell.bounds("party-settings-members");
    let entry = shell.bounds("party-settings-plugins");
    let codes = shell.bounds("party-settings-join-codes");
    assert!(members.1 < entry.1 && entry.1 < codes.1);
    let step = entry.1 - members.1;
    // The page takes the keyboard from nobody.
    tab_to(&mut shell, "party-settings-overview");
    while shell.focused().as_deref() != Some("party-settings-plugins") {
        shell.key("ArrowDown");
    }
    shell.key("Enter");
    shell.pass();
    let focused = shell.focused();
    assert_eq!(focused.as_deref(), Some("party-settings-plugins"));
    let shown = shell.model.snapshot().party_settings;
    assert_eq!(shown, Some(PartySettingsPage::Plugins));

    let pages = &mut state.party.access.pages;
    pages.retain(|page| *page != PartySettingsPage::Plugins);
    let mut shell = Harness::with(state);
    assert!(!shell.exists("party-settings-plugins"));
    assert!(close(
        shell.bounds("party-settings-join-codes").1,
        members.1 + step
    ));
}
