//! The menus of the window: one is open at a time.

use crate::model::{ShellState, VoiceBlockMenu};

pub(super) fn close_menus(state: &mut ShellState) {
    state.open_menu = None;
    state.chat.menu = None;
    state.chat.picture_menu = None;
    state.open_list = None;
    state.party_menu_open = false;
    state.channel_menu = None;
    state.home_menu = None;
    state.activities.menu = None;
    state.activities.line_menu = None;
    state.activities.page_menu = false;
    state.profile_card = None;
    state.profile.picture_menu = None;
}

pub(super) fn toggle_menu(state: &mut ShellState, menu: VoiceBlockMenu) {
    let is_open = state.open_menu == Some(menu);
    close_menus(state);
    state.open_menu = (!is_open).then_some(menu);
}
