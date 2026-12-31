//! What Night Shift says of itself.

use crate::model::PartyProfile;

/// The name and the description of Night Shift.
pub(super) fn party_profile() -> PartyProfile {
    PartyProfile {
        name: "Night Shift".to_owned(),
        description: "Late-evening voice hangout for friends. Streams welcome, no agenda."
            .to_owned(),
    }
}
