//! What the pages of the settings need done after every turn.

use super::super::effect::Effect;
use super::super::source::Sources;
use super::super::view::{Owned, ViewState};
use super::{devices_upkeep, plugins, profile, reports, updates_upkeep};
use crate::model::{SettingsPage, View};

/// Ends a capture of a shortcut when the turn changed the view or the page
/// of Settings: the keys pressed after that are not an answer to the
/// Hotkeys page. `before` is the view and the page before the turn.
pub fn capture_upkeep(view: &mut ViewState, before: (View, SettingsPage)) {
    if (view.view, view.settings_page) != before {
        view.hotkeys.capturing = None;
    }
}

/// What every turn begins with: takes what the toolkit changed by itself
/// ([`ViewState::absorb`]), and looks at what was typed. Typing starts no turn,
/// and the one that takes it may be the one that brings what somebody else
/// changed. So a text is compared here, with what the party had while it was
/// typed, and the input of the turn finds the fields as they are then.
pub fn take_in(view: &mut ViewState, sources: &Sources, seen: &mut Owned, now: Owned) {
    view.absorb(seen, now);
    fields_upkeep(view, sources);
}

/// Ends the saves that are over. The fields of a party's profile, the role and
/// the channel in the editors follow the party.
fn fields_upkeep(view: &mut ViewState, sources: &Sources) {
    let ended = view.admin.saves.follow(sources);
    for end in ended.iter().filter(|end| view.front == Some(end.party)) {
        view.admin.save_ended(end);
    }
    profile::upkeep(view, sources);
    super::admin::role_upkeep(view, sources);
    super::admin::channel_upkeep(view, sources);
}

/// The microphone test and the camera preview end with their page, and the
/// cameras are asked for when theirs comes into view; so are the updates.
/// The fields of a party's profile, the role and the channel in the editors
/// follow the party, the pages of the reports and of the plugins what there is to read,
/// and what is remembered of the touches of a key the keys.
pub fn pages_upkeep(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    fields_upkeep(view, sources);
    super::keys::upkeep(view, sources);
    let mut effects = devices_upkeep(view, sources);
    effects.extend(updates_upkeep(view, sources));
    effects.extend(reports::upkeep(view, sources));
    effects.extend(plugins::upkeep(view, sources));
    effects
}
