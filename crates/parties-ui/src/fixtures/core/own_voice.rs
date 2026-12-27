//! The user's own voice in a fixture: the mute, what the others see of it, and
//! where a phone is heard.

use super::toggle_menu;
use crate::model::{RoomActivity, ShellState, VoiceBlockMenu};

pub(super) fn own_activity(state: &ShellState) -> RoomActivity {
    if state.me.deafened {
        RoomActivity::Deafened
    } else if state.me.muted {
        RoomActivity::Muted
    } else {
        RoomActivity::Listening
    }
}

/// Copies the user's mute state to their entry in the room they are in.
fn sync_own_activity(state: &mut ShellState) {
    let activity = own_activity(state);
    let user = state.me.user;
    for member in state
        .voice_rooms
        .iter_mut()
        .flat_map(|room| &mut room.members)
    {
        if member.user == user {
            member.activity = activity;
        }
    }
}

pub(super) fn set_muted(state: &mut ShellState, muted: bool) {
    state.me.muted = muted;
    if !muted {
        // Speaking while deafened makes no sense: unmuting turns the sound back on.
        state.me.deafened = false;
    }
    sync_own_activity(state);
}

pub(super) fn toggle_sound(state: &mut ShellState) {
    state.me.deafened = !state.me.deafened;
    sync_own_activity(state);
}

pub(super) fn open_sound_menu(state: &mut ShellState) {
    if state.me.can_choose_sound_way() && state.open_menu != Some(VoiceBlockMenu::Sound) {
        toggle_menu(state, VoiceBlockMenu::Sound);
    }
}

/// What is chosen for the room the user is in goes with it.
pub(super) fn close_menus_of_the_room(state: &mut ShellState) {
    let is_of_it = |menu: &mut VoiceBlockMenu| *menu != VoiceBlockMenu::Presence;
    state.open_menu.take_if(is_of_it);
}

/// The sound goes to `device` at once, if there is such a one.
pub(super) fn hear_on(state: &mut ShellState, device: &str) {
    let ways = &mut state.me.sound_ways;
    if ways.iter().any(|way| way.device == device) {
        for way in ways {
            way.used = way.device == device;
        }
    }
}
