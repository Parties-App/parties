//! "Try again" on a party that is not reached.

use crate::model::{PartyId, PartyLink, ShellState};

/// An offline party is tried again: its row says so. So is one at whose
/// address somebody else answers; the fixture has no key to show for it.
pub(super) fn retry_party(state: &mut ShellState, party: PartyId) {
    if let Some(card) = state.home.parties.iter_mut().find(|card| card.id == party)
        && matches!(
            card.link,
            PartyLink::Offline { .. } | PartyLink::OtherServer
        )
    {
        card.link = PartyLink::Reconnecting { attempt: 1 };
    }
}
