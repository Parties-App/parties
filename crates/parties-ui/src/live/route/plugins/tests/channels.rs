//! The dialog that says where a plugin works.

use parties_proto::v2::ChannelKind;

use super::super::super::super::testing::{GENERAL, channel, table};
use super::*;
use crate::model::{ChannelId, PluginChannels, RoomId};

const LOUNGE: u64 = 60;
const LATE: u64 = 61;

/// A party with three rooms, and "Music" in the first.
fn page() -> Page {
    let mut sources = with_plugins(true);
    rooms(&mut sources, &[LOBBY, LOUNGE, LATE]);
    let mut page = Page::open(sources);
    page.lists(&[music(&[LOBBY])]);
    page.press(PluginCommand::ChooseChannels(MUSIC.to_owned()));
    page
}

fn rooms(sources: &mut Sources, ids: &[u64]) {
    let mut channels = vec![channel(GENERAL, ChannelKind::Text, "general")];
    for (id, name) in [(LOBBY, "Lobby"), (LOUNGE, "Lounge"), (LATE, "Late night")] {
        if ids.contains(&id) {
            channels.push(channel(id, ChannelKind::Voice, name));
        }
    }
    data(sources).channels = table(channels, |channel| channel.id);
}

fn music(channels: &[u64]) -> ListedPlugin {
    let mut plugin = listed(MUSIC, "Music");
    plugin.info.channel_ids = channels.to_vec();
    plugin.info.channel_kinds = vec![ChannelKind::Voice as i32];
    plugin
}

fn dialog(page: &Page) -> PluginChannels {
    match page.state().prompt {
        Some(Prompt::Plugin(PluginDialog::Channels(channels))) => channels,
        other => panic!("another dialog: {other:?}"),
    }
}

fn switches(page: &Page) -> Vec<(String, bool)> {
    let rows = dialog(page).channels.into_iter();
    rows.map(|row| (row.name, row.on)).collect()
}

fn set(page: &mut Page, room: u64, on: bool) {
    let channel = AdminChannel::Voice(RoomId(room));
    page.press(PluginCommand::SetChannel { channel, on });
}

/// The channels of the call that is not answered.
fn sent(ask: &PluginAsk) -> Vec<u64> {
    match &ask.call {
        PluginCall::SetChannels { channels, .. } => channels.clone(),
        other => panic!("not that: {other:?}"),
    }
}

fn answers(page: &mut Page, ask: PluginAsk, result: Result<(), RequestError>) {
    let PluginCall::SetChannels { plugin, channels } = ask.call else {
        panic!("not that: {:?}", ask.call);
    };
    page.done(
        ask.session,
        PluginDone::ChannelsSet {
            plugin,
            channels,
            result,
        },
    );
}

fn named(rows: &[(&str, bool)]) -> Vec<(String, bool)> {
    rows.iter()
        .map(|(name, on)| ((*name).to_owned(), *on))
        .collect()
}

#[test]
fn quick_switches_end_in_what_was_pressed_last() {
    let mut page = page();
    let lobby = [("Lobby", true), ("Lounge", false), ("Late night", false)];
    assert_eq!(switches(&page), named(&lobby));
    // Three presses before the first is answered.
    set(&mut page, LOUNGE, true);
    set(&mut page, LATE, true);
    set(&mut page, LOBBY, false);
    let now = [("Lobby", false), ("Lounge", true), ("Late night", true)];
    assert_eq!(switches(&page), named(&now));
    let first = page.only();
    assert_eq!(sent(&first), [LOBBY, LOUNGE]);

    answers(&mut page, first, Ok(()));
    // One more, with all that was pressed meanwhile.
    let second = page.change();
    assert_eq!(sent(&second), [LOUNGE, LATE]);
    assert_eq!(switches(&page), named(&now));
    // A list from between the two does not turn a switch back.
    page.lists(&[music(&[LOBBY, LOUNGE])]);
    assert_eq!(switches(&page), named(&now));
    answers(&mut page, second, Ok(()));
    page.lists(&[music(&[LOUNGE, LATE])]);
    assert_eq!(switches(&page), named(&now));
    assert_eq!(page.asked, []);
    assert_eq!(page.toasts(), Vec::<String>::new());

    let shown = page.shown().chosen.expect("a plugin");
    let names = ["Lounge".to_owned(), "Late night".to_owned()];
    assert_eq!(shown.channels, crate::l10n::list(&names));
}

#[test]
fn a_press_while_the_list_is_awaited_goes_out_with_the_ones_before() {
    let mut page = page();
    set(&mut page, LOUNGE, true);
    let first = page.only();
    answers(&mut page, first, Ok(()));
    set(&mut page, LATE, true);
    assert_eq!(sent(&page.change()), [LOBBY, LOUNGE, LATE]);
}

#[test]
fn channels_come_and_go_while_the_dialog_is_open() {
    let mut page = page();
    set(&mut page, LOUNGE, true);
    let first = page.only();
    set(&mut page, LATE, true);
    // The first room is deleted: a request that names it is refused whole.
    rooms(&mut page.sources, &[LOUNGE, LATE]);
    page.turn();
    let rows = [("Lounge", true), ("Late night", true)];
    assert_eq!(switches(&page), named(&rows));
    answers(&mut page, first, Ok(()));
    assert_eq!(sent(&page.change()), [LOUNGE, LATE]);

    rooms(&mut page.sources, &[LOBBY, LOUNGE, LATE]);
    page.turn();
    assert_eq!(switches(&page).len(), 3);
}

/// Turned off by mistake: it is still there to be turned on again, and the
/// next row does not come under the pointer.
#[test]
fn a_row_stays_while_the_dialog_is_open() {
    let mut page = page();
    page.go(Command::CancelPrompt);
    page.wait(10);
    page.lists(&[music(&[LOBBY, GENERAL])]);
    let open = PluginCommand::ChooseChannels(MUSIC.to_owned());
    page.press(open.clone());
    assert_eq!(switches(&page).last(), Some(&("general".to_owned(), true)));

    let general = AdminChannel::Text(ChannelId(GENERAL));
    let set = |on| PluginCommand::SetChannel {
        channel: general,
        on,
    };
    page.press(set(false));
    let off = ("general".to_owned(), false);
    assert_eq!(switches(&page).last(), Some(&off));
    let ask = page.only();
    answers(&mut page, ask, Ok(()));
    page.lists(&[music(&[LOBBY])]);
    assert_eq!(switches(&page).last(), Some(&off));
    page.press(set(true));
    let ask = page.only();
    assert_eq!(sent(&ask), [LOBBY, GENERAL]);
    page.press(set(false));
    answers(&mut page, ask, Ok(()));
    let ask = page.change();
    answers(&mut page, ask, Ok(()));

    // The next time it is not offered: the plugin does not work there.
    page.go(Command::CancelPrompt);
    page.press(open);
    assert_eq!(switches(&page).len(), 3);
}

/// Somebody removed the plugin: what was wished for it is not asked for, and
/// nothing is said of it.
#[test]
fn a_wish_goes_with_its_plugin() {
    let mut page = page();
    set(&mut page, LOUNGE, true);
    set(&mut page, LATE, true);
    let first = page.only();
    page.wait(10);
    page.lists(&[listed(POKER, "Poker")]);
    answers(&mut page, first, Err(conflict()));
    assert_eq!(page.toasts(), Vec::<String>::new());
    assert!(is_list(&page.only()));

    // And when the user removes it.
    let mut page = self::page();
    set(&mut page, LOUNGE, true);
    set(&mut page, LATE, true);
    let first = page.only();
    page.press(PluginCommand::AskRemove(MUSIC.to_owned()));
    page.go(Command::AcceptPrompt);
    let remove = page.only();
    let plugin = super::super::named(&music(&[]).info);
    let done = PluginDone::Removed {
        plugin,
        result: Ok(()),
    };
    page.done(remove.session, done);
    answers(&mut page, first, Ok(()));
    assert!(is_list(&page.only()));
}

/// The server refuses every channel of a plugin whose package it has not.
#[test]
fn a_plugin_without_a_package_has_no_channels_to_choose() {
    use parties_proto::v2::PluginState;
    for state in [PluginState::Unreadable, PluginState::InstallAgain] {
        let mut page = page();
        set(&mut page, LOUNGE, true);
        page.asked.clear();
        let mut plugin = music(&[LOBBY]);
        plugin.info.state = state as i32;
        page.wait(10);
        page.lists(&[plugin]);
        // The dialog goes: no switch of it would do anything.
        assert_eq!(page.state().prompt, None, "{state:?}");
        page.press(PluginCommand::ChooseChannels(MUSIC.to_owned()));
        assert_eq!(page.state().prompt, None, "{state:?}");
    }
}

#[test]
fn a_refusal_turns_the_switches_back_and_says_why() {
    let mut page = page();
    set(&mut page, LOUNGE, true);
    set(&mut page, LATE, true);
    let first = page.only();
    answers(&mut page, first, Err(conflict()));
    let failed = msg::failed_save_plugin_channels("Music");
    assert_eq!(page.toasts(), [text::refused(&failed, &conflict())]);
    let before = [("Lobby", true), ("Lounge", false), ("Late night", false)];
    assert_eq!(switches(&page), named(&before));
    // Only how things are is asked for.
    assert!(is_list(&page.only()));
}

#[test]
fn a_wish_is_carried_out_after_the_page_was_left() {
    let mut page = page();
    set(&mut page, LOUNGE, true);
    set(&mut page, LATE, true);
    page.go(Command::ClosePartySettings);
    let first = page.only();
    answers(&mut page, first, Ok(()));
    let second = page.only();
    assert_eq!(sent(&second), [LOBBY, LOUNGE, LATE]);
    answers(&mut page, second, Ok(()));
    assert_eq!(page.asked, []);
    // Nothing of it is held any more.
    assert_eq!(page.view.admin.plugins.wished(SessionKey(1), MUSIC), None);
}

#[test]
fn only_the_rows_of_the_dialog_can_be_switched() {
    let mut page = page();
    let channel = AdminChannel::Text(ChannelId(GENERAL));
    let on = true;
    assert_eq!(page.press(PluginCommand::SetChannel { channel, on }), []);
    // As it stands already.
    set(&mut page, LOBBY, true);
    assert_eq!(page.asked, []);
    page.go(Command::CancelPrompt);
    set(&mut page, LOUNGE, true);
    assert_eq!(page.asked, []);
}
