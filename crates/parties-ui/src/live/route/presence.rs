//! Whether the user can be reached, for every party at once.

use parties_proto::v2;

use super::super::effect::{Effect, PartyRequest};
use super::super::source::Sources;
use super::super::view::ViewState;
use super::{everywhere, save};
use crate::model::Presence;
use crate::msg;

/// "Do not disturb" is a state of the client: kept, and told to every party it
/// connects to from now on.
pub(super) fn set(view: &mut ViewState, sources: &Sources, presence: Presence) -> Vec<Effect> {
    view.open_menu = None;
    let mut effects = save(sources, |settings| {
        settings.app.do_not_disturb = presence == Presence::DoNotDisturb;
    });
    effects.extend(everywhere(sources, msg::failed_change_status(), || {
        PartyRequest::SetPresence(v2::SetPresence {
            presence: as_sent(presence) as i32,
        })
    }));
    effects
}

/// The presence as the wire names it.
fn as_sent(presence: Presence) -> v2::Presence {
    match presence {
        Presence::Online => v2::Presence::Online,
        Presence::Idle => v2::Presence::Idle,
        Presence::DoNotDisturb => v2::Presence::DoNotDisturb,
        Presence::Offline => v2::Presence::Offline,
    }
}
