//! When the list is asked for, and what of it the page keeps.

use parties_core::ConnectionState;
use parties_perm::Permissions;
use parties_proto::v2::{PluginCause, PluginState};

use super::*;

#[test]
fn the_list_is_asked_for_when_the_page_opens_and_every_ten_seconds() {
    let mut page = Page::open(with_plugins(true));
    assert_eq!(page.shown().state, PluginsState::Loading);
    page.lists(&two());
    assert_eq!(page.names(), ["Music", "Poker"]);
    assert_eq!(page.asked, []);

    page.wait(9);
    assert_eq!(page.asked, []);
    page.wait(1);
    // The next is due so long after the answer, however long that takes.
    page.wait(60);
    page.lists(&two()[..1]);
    assert_eq!(page.names(), ["Music"]);
    page.wait(9);
    assert_eq!(page.asked, []);
    page.wait(1);
    assert!(is_list(&page.only()));
}

#[test]
fn many_events_make_one_more_list_wait_and_no_two_are_on_their_way() {
    let mut page = Page::open(with_plugins(true));
    for ids in [&[MUSIC][..], &[], &[POKER], &[MUSIC, POKER]] {
        data(&mut page.sources).plugins = running(ids);
        page.turn();
    }
    page.lists(&two());
    // One for all of what came meanwhile.
    page.lists(&two());
    assert_eq!(page.asked, []);

    // A plugin that begins, ends or goes is an event of the party. A turn in
    // which nothing did asks for nothing.
    page.turn();
    assert_eq!(page.asked, []);
    data(&mut page.sources).plugins = running(&[MUSIC]);
    page.turn();
    assert!(is_list(&page.only()));
}

#[test]
fn nothing_is_asked_for_while_nobody_sees_the_page() {
    let leaves: [fn(&mut Page); 5] = [
        |page| {
            page.go(Command::ShowPartySettings(PartySettingsPage::Members));
        },
        |page| {
            page.go(Command::ClosePartySettings);
        },
        // Minimised, or behind the icon in the tray.
        |page| {
            page.view.shown = false;
            page.turn();
        },
        |page| {
            page.view.view = View::Home;
            page.turn();
        },
        |page| {
            data(&mut page.sources).connection = ConnectionState::Reconnecting {
                attempt: 1,
                retry_in: core::time::Duration::ZERO,
            };
            page.turn();
        },
    ];
    for (place, leave) in leaves.into_iter().enumerate() {
        let mut page = Page::with(&two());
        leave(&mut page);
        page.asked.clear();
        data(&mut page.sources).plugins = running(&[MUSIC]);
        page.turn();
        for _ in 0..3 {
            page.wait(10);
        }
        assert_eq!(page.asked, [], "{place}");
        assert_eq!(page.view.next_expiry(), None, "{place}");
    }
}

#[test]
fn a_page_that_comes_back_into_view_asks_at_once() {
    let mut page = Page::with(&two());
    page.view.shown = false;
    page.turn();
    page.wait(2);
    page.view.shown = true;
    page.turn();
    // What it had stays on show meanwhile.
    assert_eq!(page.names(), ["Music", "Poker"]);
    assert!(is_list(&page.only()));
}

#[test]
fn a_list_that_fails_is_said_only_while_there_is_none() {
    let mut page = Page::open(with_plugins(true));
    page.list_answers(Err(conflict()));
    assert_eq!(page.shown().state, PluginsState::Failed);
    assert_eq!(page.toasts(), Vec::<String>::new());

    page.press(PluginCommand::Load);
    assert_eq!(page.shown().state, PluginsState::Loading);
    page.lists(&two());
    page.wait(10);
    page.list_answers(Err(conflict()));
    assert_eq!(page.shown().state, PluginsState::Ready);
    assert_eq!(page.names(), ["Music", "Poker"]);
    // And the page goes on looking.
    page.wait(10);
    assert!(is_list(&page.only()));
}

#[test]
fn a_list_nobody_could_ask_for_is_asked_for_again() {
    let mut page = Page::open(with_plugins(true));
    let ask = page.only();
    page.view.not_asked(&[Effect::Plugins(Box::new(ask))]);
    page.turn();
    assert!(is_list(&page.only()));
}

#[test]
fn the_first_is_on_show_and_the_choice_stays_with_its_plugin() {
    let mut page = Page::with(&two());
    let shown = |page: &Page| page.shown().chosen.map(|chosen| chosen.name);
    assert_eq!(shown(&page).as_deref(), Some("Music"));
    page.press(PluginCommand::Select(POKER.to_owned()));
    assert_eq!(shown(&page).as_deref(), Some("Poker"));

    // Others come before it and go.
    page.wait(10);
    let chess = listed("org.example.chess", "Chess");
    page.lists(&[chess, listed(POKER, "Poker")]);
    assert_eq!(shown(&page).as_deref(), Some("Poker"));
    page.wait(10);
    page.lists(&two()[..1]);
    assert_eq!(shown(&page).as_deref(), Some("Music"));

    // One that is not in the list cannot be chosen.
    page.press(PluginCommand::Select("org.example.none".to_owned()));
    assert_eq!(shown(&page).as_deref(), Some("Music"));
    page.wait(10);
    page.lists(&[]);
    assert_eq!(shown(&page), None);
    assert_eq!(page.shown().state, PluginsState::Ready);
}

/// Nobody pressed a row: what the user reads, and the button beside it, stay
/// all the same.
#[test]
fn the_plugin_on_show_stays_when_another_comes_before_it() {
    let mut page = Page::with(&two());
    let shown = |page: &Page| page.shown().chosen.map(|chosen| chosen.id);
    assert_eq!(shown(&page).as_deref(), Some(MUSIC));
    page.wait(10);
    let [music, poker] = two();
    page.lists(&[
        listed("org.example.chess", "Chess"),
        music.clone(),
        poker.clone(),
    ]);
    assert_eq!(shown(&page).as_deref(), Some(MUSIC));

    // It goes: the next one is on show, and after the last one the one
    // before it.
    page.wait(10);
    page.lists(&[listed("org.example.chess", "Chess"), poker]);
    assert_eq!(shown(&page).as_deref(), Some(POKER));
    page.wait(10);
    page.lists(&[
        listed("org.example.backgammon", "Backgammon"),
        listed("org.example.chess", "Chess"),
    ]);
    assert_eq!(shown(&page).as_deref(), Some("org.example.chess"));
}

#[test]
fn plugins_without_an_id_of_their_own_are_not_held() {
    let page = Page::with(&[
        listed(MUSIC, "Music"),
        listed("", "Nameless"),
        listed(MUSIC, "Music once more"),
        listed(POKER, "Poker"),
    ]);
    assert_eq!(page.names(), ["Music", "Poker"]);
}

#[test]
fn the_time_of_the_next_start_follows_the_clock() {
    let mut stopped = listed(MUSIC, "Music");
    stopped.info.state = PluginState::Failed as i32;
    stopped.info.cause = PluginCause::Fault as i32;
    stopped.info.retry_in_ms = 65_000;
    let mut page = Page::with(&[stopped]);
    let stands = |page: &Page| page.shown().rows[0].stands.clone();
    let named = msg::plugins_is_stopped_until(&text::clock(NOW + 65_000));
    assert_eq!(stands(&page), named);

    // The next look does not come before the time stops being named: the page
    // has to notice by itself.
    page.wait(4);
    assert_eq!(stands(&page), named);
    let due = page.view.next_expiry().expect("the page looks again");
    assert!(due > page.now && due < NOW + 10_000, "{}", due - NOW);
    page.now = due;
    page.settle(Outcome::Tick);
    assert_eq!(stands(&page), msg::plugins_is_stopped_briefly());
    // It is told once, and not turn after turn.
    let next = page.view.next_expiry().expect("the page looks again");
    assert!(next > page.now);
}

#[test]
fn the_page_goes_with_the_right_and_with_the_offer() {
    let takes: [fn(&mut PartyData); 2] = [
        |party| party.server_permissions = Permissions::VIEW_CHANNEL,
        |party| party.plugins.offered = false,
    ];
    for (place, take) in takes.into_iter().enumerate() {
        for owns in [false, true] {
            // An administrator has every right as long as they are one.
            if owns && place == 0 {
                continue;
            }
            let mut page = Page::open(with_plugins(owns));
            page.lists(&two());
            page.press(PluginCommand::ChooseChannels(MUSIC.to_owned()));
            assert!(page.state().prompt.is_some());
            let entries = page.state().party.access.pages;
            assert!(entries.contains(&PartySettingsPage::Plugins));

            take(data(&mut page.sources));
            page.turn();
            page.wait(10);
            let state = page.state();
            assert_eq!(page.asked, [], "{place}");
            assert_eq!(state.prompt, None, "{place}");
            assert_ne!(state.party_settings, Some(PartySettingsPage::Plugins));
            assert!(
                !state
                    .party
                    .access
                    .pages
                    .contains(&PartySettingsPage::Plugins)
            );
            // A press that was under way does nothing.
            let on = false;
            let plugin = MUSIC.to_owned();
            assert_eq!(page.press(PluginCommand::Turn { plugin, on }), []);
        }
    }
}
