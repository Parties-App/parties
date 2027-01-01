//! The dialog before a plugin is removed.

use super::*;

fn asking() -> Page {
    let mut page = Page::with(&two());
    page.press(PluginCommand::AskRemove(MUSIC.to_owned()));
    page
}

fn removal(page: &Page) -> Option<PluginRemoval> {
    match page.state().prompt {
        Some(Prompt::Plugin(PluginDialog::Remove(removal))) => Some(removal),
        None => None,
        other => panic!("another dialog: {other:?}"),
    }
}

fn removed(result: Result<(), RequestError>) -> PluginDone {
    let plugin = NamedPlugin {
        id: MUSIC.to_owned(),
        name: "Music".to_owned(),
    };
    PluginDone::Removed { plugin, result }
}

#[test]
fn the_files_are_kept_unless_somebody_says_otherwise() {
    for keep in [true, false] {
        let mut page = asking();
        assert!(removal(&page).expect("the question").keep_files);
        page.press(PluginCommand::KeepFiles(keep));
        // The next list changes nothing of what was chosen.
        page.wait(10);
        page.lists(&two());
        assert_eq!(removal(&page).expect("the question").keep_files, keep);
        page.go(Command::AcceptPrompt);
        let ask = page.only();
        let PluginCall::Remove { plugin, keep_files } = ask.call else {
            panic!("not that: {:?}", ask.call);
        };
        assert_eq!((plugin.id.as_str(), keep_files), (MUSIC, keep));
    }
}

#[test]
fn the_question_stays_until_the_party_answered() {
    let mut page = asking();
    page.go(Command::AcceptPrompt);
    assert!(removal(&page).expect("the question").removing);
    page.go(Command::AcceptPrompt);
    page.press(PluginCommand::KeepFiles(false));
    assert!(removal(&page).expect("the question").keep_files);
    let ask = page.only();
    page.done(ask.session, removed(Ok(())));
    assert_eq!(removal(&page), None);
    // It is gone at once, and the next is on show.
    assert_eq!(page.names(), ["Poker"]);
    assert_eq!(page.shown().chosen.expect("a plugin").id, POKER);
    page.lists(&two()[1..]);
    assert_eq!(page.names(), ["Poker"]);
    assert_eq!(page.toasts(), Vec::<String>::new());
}

#[test]
fn a_refusal_is_said_and_can_be_tried_again() {
    let mut page = asking();
    page.go(Command::AcceptPrompt);
    let ask = page.only();
    page.done(ask.session, removed(Err(conflict())));
    let failed = msg::failed_remove_plugin("Music");
    assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
    assert!(!removal(&page).expect("the question").removing);
    page.go(Command::AcceptPrompt);
    assert!(matches!(page.change().call, PluginCall::Remove { .. }));
}

#[test]
fn a_dialog_goes_with_its_plugin() {
    let mut page = asking();
    page.wait(10);
    page.lists(&two()[1..]);
    assert_eq!(removal(&page), None);
    // And with its page.
    page.press(PluginCommand::AskRemove(POKER.to_owned()));
    assert!(removal(&page).is_some());
    page.go(Command::ShowPartySettings(PartySettingsPage::Members));
    assert_eq!(removal(&page), None);
}

#[test]
fn a_plugin_that_is_being_read_or_changed_is_not_removed() {
    let mut page = Page::with(&two());
    let (plugin, on) = (MUSIC.to_owned(), false);
    page.press(PluginCommand::Turn { plugin, on });
    page.press(PluginCommand::AskRemove(MUSIC.to_owned()));
    assert_eq!(removal(&page), None);

    let mut checking = listed(MUSIC, "Music");
    checking.info.state = parties_proto::v2::PluginState::Checking as i32;
    let mut page = Page::with(&[checking]);
    let shown = page.shown().chosen.expect("a plugin");
    assert_eq!((shown.removes, shown.channels_open), (Some(false), false));
    page.press(PluginCommand::AskRemove(MUSIC.to_owned()));
    page.press(PluginCommand::ChooseChannels(MUSIC.to_owned()));
    assert_eq!(page.state().prompt, None);
}
