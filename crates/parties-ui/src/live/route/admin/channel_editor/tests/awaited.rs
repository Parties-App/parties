//! A room that the user just made: the party may answer before it tells
//! everybody of it, and may never tell this user.

use super::*;
use crate::model::ToastKind;

/// The page with the Lobby and the Lounge, and Quiet was just made.
fn waiting() -> Page {
    let mut page = Page::open();
    page.has(&[LOBBY, LOUNGE]);
    page.turn();
    page.asks_for_a_room();
    page.made(QUIET);
    page
}

#[test]
fn a_new_room_is_on_show_once_it_is_there_with_its_own_name() {
    let mut page = waiting();
    page.shows(LOBBY, "Lobby");
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    page.shows(QUIET, "Quiet");
    assert_eq!(page.commits(), []);
}

/// It never comes: the page is as good as before.
#[test]
fn the_room_on_show_is_changed_while_another_is_waited_for() {
    let mut page = waiting();
    page.types("Foyer");
    assert_eq!(page.commits(), [(LOBBY, Some("Foyer".to_owned()))]);
    let everyone = RoleId(data(&mut page.sources).everyone_role_id);
    let sent = page.allows(LOBBY, everyone, Permissions::CONNECT);
    assert_eq!(sent.len(), 1);
}

/// Whoever goes on with the room on show keeps it, and what they typed.
#[test]
fn a_change_of_the_room_on_show_ends_the_waiting() {
    let mut page = waiting();
    page.types("Foyer");
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    page.shows(LOBBY, "Foyer");

    let mut page = waiting();
    page.writes(|held| held.admin_channel_topic = "Doors open".to_owned());
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    let (_, update) = page.commit().expect("a topic");
    assert_eq!(update.channel_id, LOBBY);

    // A role that was added to the overrides stands nowhere but here.
    let mut page = waiting();
    has_roles(&mut page, &[10]);
    page.does(Command::Admin(AdminCommand::AddOverrideRole));
    page.does(Command::Pick(10));
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    page.shows(LOBBY, "Lobby");
    assert_eq!(page.view.admin.extra_overrides, [RoleId(10)]);
}

#[test]
fn a_press_on_a_row_ends_the_waiting() {
    for pressed in [LOBBY, LOUNGE] {
        let mut page = waiting();
        page.select(pressed);
        page.has(&[LOBBY, LOUNGE, QUIET]);
        page.turn();
        page.shows(pressed, name_of(pressed));
    }
}

/// The answer comes after the press.
#[test]
fn a_press_on_a_row_ends_the_waiting_for_the_answer_too() {
    let mut page = Page::open();
    page.has(&[LOBBY, LOUNGE]);
    page.asks_for_a_room();
    page.select(LOUNGE);
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.made(QUIET);
    page.shows(LOUNGE, "Lounge");
}

#[test]
fn leaving_the_page_ends_the_waiting() {
    let away = [
        Command::ClosePartySettings,
        Command::ShowPartySettings(PartySettingsPage::Overview),
    ];
    for away in away {
        let mut page = waiting();
        page.does(away);
        page.has(&[LOBBY, LOUNGE, QUIET]);
        page.does(Command::ShowPartySettings(PartySettingsPage::Channels));
        page.shows(LOBBY, "Lobby");
    }
}

/// A room is made from the menu of the party too, with the page closed.
#[test]
fn a_room_made_elsewhere_is_on_show_when_the_page_opens() {
    let mut page = Page::open();
    page.has(&[LOBBY, LOUNGE]);
    page.does(Command::ClosePartySettings);
    page.asks_for_a_room();
    page.made(QUIET);
    page.turn();
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    page.does(Command::ShowPartySettings(PartySettingsPage::Channels));
    page.shows(QUIET, "Quiet");
}

/// What was open for the room before closes, as when that one goes.
#[test]
fn what_is_open_for_the_room_before_closes_when_the_new_one_comes() {
    let mut page = waiting();
    page.view.open_list = Some(ListField::ChannelUserLimit);
    page.turn();
    assert_eq!(page.view.open_list, Some(ListField::ChannelUserLimit));
    page.has(&[LOBBY, LOUNGE, QUIET]);
    page.turn();
    assert_eq!(page.view.open_list, None);
}

/// The user may make rooms and not see this one. It was made.
#[test]
fn a_room_that_its_maker_may_not_see_was_made_all_the_same() {
    let said = [
        (true, "The room was made, but you cannot see it."),
        (false, "The channel was made, but you cannot see it."),
    ];
    for (voice, text) in said {
        let mut page = Page::open();
        page.answers(Then::NewChannel { voice }, Ok(Answer::Channel(None)));
        let toast = &page.view.toasts[0].toast;
        assert_eq!((toast.text.as_str(), &toast.kind), (text, &ToastKind::Done));
        page.shows(LOBBY, "Lobby");
    }
}
