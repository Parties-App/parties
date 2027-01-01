//! Turning on and off, approving, and "Leave the rest off".

use parties_proto::v2::{PluginAbilityKind, PluginCause, PluginState};

use super::super::super::super::testing::plugins::ability;
use super::*;
use crate::model::{PluginsOffer, Press};

fn turn(on: bool) -> PluginCommand {
    let plugin = MUSIC.to_owned();
    PluginCommand::Turn { plugin, on }
}

fn switch(on: bool, press: Press) -> PluginHead {
    PluginHead::Switch { on, press }
}

fn music() -> NamedPlugin {
    NamedPlugin {
        id: MUSIC.to_owned(),
        name: "Music".to_owned(),
    }
}

fn turned(on: bool, result: Result<(), RequestError>) -> PluginDone {
    PluginDone::Turned {
        plugin: music(),
        on,
        result,
    }
}

/// "Music" is off, as the server says it.
fn off() -> ListedPlugin {
    let mut plugin = listed(MUSIC, "Music");
    plugin.info.enabled = false;
    plugin.info.state = PluginState::Off as i32;
    plugin
}

/// "Music" waits for the owner to approve what a version of it asks for.
fn waiting(is_update: bool) -> ListedPlugin {
    let mut plugin = listed(MUSIC, "Music");
    plugin.info.enabled = is_update;
    plugin.info.state = PluginState::NeedsApproval as i32;
    plugin.info.is_update = is_update;
    plugin.info.abilities = vec![ability(PluginAbilityKind::ChatPost, "chat-post", false)];
    plugin
}

/// The button of the head, pressed.
fn approve(page: &Page) -> PluginCommand {
    match page.head() {
        PluginHead::Approve {
            approval, turns_on, ..
        } => PluginCommand::Approve { approval, turns_on },
        other => panic!("nothing to approve: {other:?}"),
    }
}

#[test]
fn a_switch_is_asked_for_once_and_waits_until_a_list_says_so() {
    let mut page = Page::with(&[listed(MUSIC, "Music")]);
    assert_eq!(page.head(), switch(true, Press::Acts));
    page.press(turn(false));
    // It stands as it was pressed, and pressing on does nothing.
    assert_eq!(page.head(), switch(false, Press::Waits));
    assert_eq!(page.press(turn(false)), []);
    assert_eq!(page.press(turn(true)), []);
    let ask = page.only();
    let plugin = music();
    assert_eq!(ask.call, PluginCall::Turn { plugin, on: false });

    page.done(ask.session, turned(false, Ok(())));
    assert_eq!(page.head(), switch(false, Press::Waits));
    assert_eq!(page.press(turn(true)), []);
    page.lists(&[off()]);
    assert_eq!(page.head(), switch(false, Press::Acts));
    assert_eq!(page.toasts(), Vec::<String>::new());
}

#[test]
fn a_switch_the_party_refuses_goes_back_and_says_why() {
    let texts = [
        (true, msg::failed_turn_on_plugin("Music")),
        (false, msg::failed_turn_off_plugin("Music")),
    ];
    for (on, failed) in texts {
        let before = if on { off() } else { listed(MUSIC, "Music") };
        let mut page = Page::with(&[before]);
        page.press(turn(on));
        let ask = page.only();
        page.done(ask.session, turned(on, Err(conflict())));
        assert_eq!(page.head(), switch(!on, Press::Acts));
        assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
        // How things are is asked for, whatever the answer was.
        assert!(is_list(&page.only()));
    }
}

#[test]
fn a_list_from_before_a_change_does_not_undo_it() {
    let mut page = Page::with(&[listed(MUSIC, "Music")]);
    page.wait(10);
    page.press(turn(false));
    let ask = page.change();
    page.done(ask.session, turned(false, Ok(())));
    // This one was on its way before the party took the change.
    page.lists(&[listed(MUSIC, "Music")]);
    assert_eq!(page.head(), switch(false, Press::Waits));
    assert_eq!(page.shown().rows.len(), 1);
    page.lists(&[off()]);
    assert_eq!(page.head(), switch(false, Press::Acts));
}

#[test]
fn a_change_goes_on_while_the_page_is_closed() {
    let mut page = Page::with(&[listed(MUSIC, "Music")]);
    page.press(turn(false));
    page.go(Command::ClosePartySettings);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[listed(MUSIC, "Music")]);
    assert_eq!(page.head(), switch(false, Press::Waits));
    assert_eq!(page.press(turn(false)), []);

    // What it did not do is said wherever the user is by now.
    page.go(Command::ClosePartySettings);
    let ask = page.only();
    page.done(ask.session, turned(false, Err(conflict())));
    assert_eq!(page.toasts().len(), 1);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[listed(MUSIC, "Music")]);
    assert_eq!(page.head(), switch(true, Press::Acts));
}

#[test]
fn a_change_that_was_taken_is_not_waited_for_once_the_page_is_closed() {
    let mut page = Page::with(&[listed(MUSIC, "Music")]);
    page.press(turn(false));
    let ask = page.only();
    page.done(ask.session, turned(false, Ok(())));
    page.go(Command::ClosePartySettings);
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[off()]);
    assert_eq!(page.head(), switch(false, Press::Acts));
}

#[test]
fn a_switch_nobody_could_ask_for_acts_again() {
    let mut page = Page::with(&[listed(MUSIC, "Music")]);
    let effects = page.press(turn(false));
    page.view.not_asked(&effects);
    assert_eq!(page.head(), switch(true, Press::Acts));
}

#[test]
fn a_plugin_without_a_package_that_was_read_is_not_turned() {
    let at_rest = [
        PluginState::Checking,
        PluginState::Unreadable,
        PluginState::InstallAgain,
    ];
    for state in at_rest {
        let mut plugin = listed(MUSIC, "Music");
        plugin.info.state = state as i32;
        let mut page = Page::with(&[plugin]);
        assert_eq!(page.head(), switch(true, Press::Rests), "{state:?}");
        assert_eq!(page.press(turn(false)), [], "{state:?}");
    }
}

#[test]
fn approving_names_what_stands_on_the_page() {
    for is_update in [false, true] {
        let mut page = Page::with(&[waiting(is_update)]);
        let press = approve(&page);
        // Another version is installed, and the list says so, before the
        // press arrives: the person has not seen what it asks for.
        let mut newer = waiting(is_update);
        newer.info.version = "9.0.0".to_owned();
        newer.info.sha512 = vec![9; 64].into();
        newer
            .info
            .abilities
            .push(ability(PluginAbilityKind::ChatRead, "chat-read", false));
        page.wait(10);
        page.lists(&[newer.clone()]);
        page.press(press);
        let ask = page.only();
        let PluginCall::Approve {
            approval, turns_on, ..
        } = ask.call
        else {
            panic!("not an approval: {:?}", ask.call);
        };
        assert_eq!(approval, waiting(is_update).approval());
        assert_eq!(turns_on, !is_update);

        // The party has another one, and says so.
        page.done(
            ask.session,
            PluginDone::Approved {
                plugin: music(),
                result: Err(conflict()),
                turned_on: None,
            },
        );
        let failed = msg::failed_approve_plugin("Music");
        assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
        page.lists(&[newer]);
        let shown = page.shown().chosen.expect("a plugin");
        assert!(shown.version.contains("9.0.0"), "{}", shown.version);
        assert_eq!(shown.abilities.map(|rows| rows.len()), Some(2));
    }
}

#[test]
fn approving_twice_asks_once() {
    let mut page = Page::with(&[waiting(false)]);
    let press = approve(&page);
    page.press(press.clone());
    assert!(matches!(
        page.head(),
        PluginHead::Approve {
            press: Press::Waits,
            ..
        }
    ));
    assert_eq!(page.press(press), []);
    let ask = page.only();
    let done = PluginDone::Approved {
        plugin: music(),
        result: Ok(()),
        turned_on: Some(Err(conflict())),
    };
    page.done(ask.session, done);
    // Approved it is; what failed is turning it on.
    let failed = msg::failed_turn_on_plugin("Music");
    assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
    page.lists(&[off()]);
    assert_eq!(page.head(), switch(false, Press::Acts));
}

#[test]
fn nobody_approves_what_this_version_does_not_know() {
    let mut plugin = waiting(false);
    let abilities = &mut plugin.info.abilities;
    abilities.push(ability(PluginAbilityKind::Unspecified, "mind-read", false));
    let mut page = Page::with(&[plugin]);
    let press = approve(&page);
    assert!(matches!(
        page.head(),
        PluginHead::Approve {
            press: Press::Rests,
            ..
        }
    ));
    assert_eq!(page.press(press), []);
}

/// A name of nothing that anybody sees is that of a plugin that was not read:
/// the page does not say what it may do.
#[test]
fn nobody_approves_what_the_page_does_not_say() {
    let mut plugin = waiting(false);
    plugin.info.name = "\u{200b}\u{feff}".to_owned();
    let mut page = Page::with(&[plugin]);
    assert_eq!(page.shown().chosen.expect("a plugin").abilities, None);
    let press = approve(&page);
    assert!(matches!(
        page.head(),
        PluginHead::Approve {
            press: Press::Rests,
            ..
        }
    ));
    assert_eq!(page.press(press), []);
}

#[test]
fn only_the_owner_approves_and_removes() {
    let mut page = Page::open(with_plugins(false));
    page.lists(&[waiting(true)]);
    assert_eq!(page.head(), PluginHead::Nothing);
    let shown = page.shown();
    assert!(!shown.is_owner);
    assert_eq!(shown.chosen.expect("a plugin").removes, None);

    let approval = PluginApproval {
        plugin: MUSIC.to_owned(),
        version: "1.2.0".to_owned(),
        capabilities: vec!["chat-post".to_owned()],
        sha512: vec![3; 64],
    };
    let turns_on = false;
    assert_eq!(
        page.press(PluginCommand::Approve { approval, turns_on }),
        []
    );
    assert_eq!(page.press(PluginCommand::AskRemove(MUSIC.to_owned())), []);
    assert_eq!(page.state().prompt, None);
}

/// "Music" and "Poker", which the server turned off with all others, and one
/// that somebody turned off.
fn all_off() -> Vec<ListedPlugin> {
    let mut plugins = two().to_vec();
    for plugin in &mut plugins {
        plugin.info.enabled = false;
        plugin.info.state = PluginState::Off as i32;
        plugin.info.cause = PluginCause::EndedOften as i32;
    }
    let mut chess = listed("org.example.chess", "Chess");
    chess.info.enabled = false;
    chess.info.state = PluginState::Off as i32;
    plugins.push(chess);
    plugins
}

#[test]
fn leaving_the_rest_off_turns_off_what_the_server_did_and_nothing_else() {
    let mut page = Page::with(&all_off());
    assert_eq!(page.shown().all_off, PluginsOffer::Offered);
    page.press(PluginCommand::LeaveRestOff);
    assert_eq!(page.shown().all_off, PluginsOffer::UnderWay);
    assert_eq!(page.press(PluginCommand::LeaveRestOff), []);
    let ask = page.only();
    let PluginCall::TurnOff(asked) = ask.call else {
        panic!("not that: {:?}", ask.call);
    };
    let names: Vec<&str> = asked.iter().map(|plugin| plugin.name.as_str()).collect();
    assert_eq!(names, ["Music", "Poker"]);

    // The second failed: it is the one that is still offered.
    let failed = Some((1, conflict()));
    page.done(ask.session, PluginDone::TurnedOff { asked, failed });
    let failed = msg::failed_turn_off_plugin("Poker");
    assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
    let mut now = all_off();
    now[0].info.cause = PluginCause::TurnedOff as i32;
    page.lists(&now);
    assert_eq!(page.shown().all_off, PluginsOffer::Offered);
    now[1].info.cause = PluginCause::TurnedOff as i32;
    page.wait(10);
    page.lists(&now);
    assert_eq!(page.shown().all_off, PluginsOffer::None);
}
