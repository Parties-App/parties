//! The pages of the reports and the state, step by step, without a window.

use std::sync::{Arc, Mutex};

use super::{
    super::tests::{party, phone, take},
    CenterView, Command, Navigation, PartySettingsPage, Place, ReportCommand, ReportId, Tab, View,
};
use crate::{
    fixtures::{self, Pictures, REPORT_MAKS},
    model::{RoomRef, ShellState},
};

/// What the state is once it did what the page of the reports says, with
/// `report` opened there.
fn reports(report: Option<ReportId>) -> ShellState {
    let mut state = fixtures::glass_reports(&Pictures::none(), report);
    state.center = CenterView::Lists;
    state
}

/// A phone on the page of a party, once it was drawn.
fn at_party() -> (Navigation, Arc<Mutex<Vec<Command>>>) {
    let (navigation, sent) = phone(party());
    navigation.follow();
    (navigation, sent)
}

fn moves_on(navigation: &Navigation, state: &ShellState) {
    navigation.model().apply(state.clone());
    navigation.follow();
}

const SHOW: Command = Command::ShowPartySettings(PartySettingsPage::Reports);
const CLOSE: Command = Command::Reports(ReportCommand::Show(None));

#[test]
fn a_report_has_its_page_once_the_state_opened_it_and_back_closes_that() {
    let (navigation, sent) = at_party();
    navigation.open_reports();
    assert_eq!(take(&sent).last(), Some(&SHOW));
    moves_on(&navigation, &reports(None));
    take(&sent);

    navigation.open_report(REPORT_MAKS);
    let show = Command::Reports(ReportCommand::Show(Some(REPORT_MAKS)));
    assert_eq!(take(&sent), [show]);
    assert_eq!(navigation.place(), Place::Reports, "nothing is there yet");

    moves_on(&navigation, &reports(Some(REPORT_MAKS)));
    navigation.follow();
    assert_eq!(navigation.place(), Place::Report);
    assert_eq!(take(&sent), []);

    assert!(navigation.back());
    assert_eq!(navigation.place(), Place::Reports);
    assert_eq!(take(&sent), [CLOSE]);
    // Nothing answered yet: the page does not come again by itself.
    navigation.follow();
    assert_eq!(navigation.place(), Place::Reports);

    moves_on(&navigation, &reports(None));
    assert!(navigation.back());
    assert_eq!(navigation.place(), Place::Party);
    assert_eq!(take(&sent), [Command::ClosePartySettings]);
}

#[test]
fn a_report_that_is_gone_takes_its_page_with_it() {
    for elsewhere in [false, true] {
        let (navigation, _) = at_party();
        navigation.open_reports();
        moves_on(&navigation, &reports(None));
        moves_on(&navigation, &reports(Some(REPORT_MAKS)));
        if elsewhere {
            navigation.press(Tab::You);
        }
        moves_on(&navigation, &reports(None));
        if elsewhere {
            assert_eq!(navigation.place(), Place::You);
            navigation.press(Tab::Parties);
        }
        assert_eq!(navigation.place(), Place::Reports);
    }
}

#[test]
fn the_way_to_a_message_goes_to_the_chat_and_leaves_the_list_where_it_was() {
    let (navigation, sent) = at_party();
    navigation.open(Place::Channels);
    navigation.open_reports();
    moves_on(&navigation, &reports(None));
    moves_on(&navigation, &reports(Some(REPORT_MAKS)));
    take(&sent);
    let mut state = party();
    state.center = CenterView::Chat;
    moves_on(&navigation, &state);
    assert_eq!(navigation.place(), Place::Channel);
    assert_eq!(take(&sent), [], "the state is there already");
    assert!(navigation.back());
    assert_eq!(navigation.place(), Place::Channels);
    navigation.press(Tab::Parties);
    assert_eq!(navigation.place(), Place::Reports);
}

#[test]
fn who_may_not_read_reports_any_more_is_back_at_the_party() {
    for refused in [false, true] {
        let (navigation, sent) = at_party();
        navigation.open_reports();
        moves_on(&navigation, &reports(None));
        moves_on(&navigation, &reports(Some(REPORT_MAKS)));
        take(&sent);
        let mut state = reports(None);
        let access = &mut state.party.access;
        if refused {
            access.refused.push(PartySettingsPage::Reports);
        } else {
            access
                .pages
                .retain(|page| *page != PartySettingsPage::Reports);
        }
        moves_on(&navigation, &state);
        assert_eq!(navigation.place(), Place::Party, "refused: {refused}");
        assert_eq!(take(&sent), [Command::ClosePartySettings]);
    }
}

#[test]
fn the_room_of_another_party_takes_the_reports_of_the_first_away() {
    let (navigation, _) = at_party();
    navigation.open_reports();
    moves_on(&navigation, &reports(None));
    navigation.open_own_room();
    let mut state = party();
    let room = RoomRef::here(fixtures::ROOM_GENERAL, "Lounge", fixtures::PARTY_OLD_GUILD);
    state.me.room = Some(room);
    state.switcher.connected = Some(fixtures::PARTY_OLD_GUILD);
    state.switcher.view = View::Party(fixtures::PARTY_OLD_GUILD);
    moves_on(&navigation, &state);
    assert_eq!(navigation.place(), Place::Room, "the phone asked for it");
    navigation.press(Tab::Parties);
    assert_eq!(navigation.place(), Place::Party);
}
