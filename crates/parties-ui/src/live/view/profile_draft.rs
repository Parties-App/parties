use parties_proto::v2;

use super::Typed;
use crate::model::{PartyProfile, description_kept, party_name_kept};

/// What the user typed into the fields of the party's profile and did not
/// save. A field without a text here shows what the party has: when
/// somebody else changes it, the field follows, and what was typed stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileDraft {
    pub name: Typed,
    pub description: Typed,
}

impl ProfileDraft {
    /// The profile as the party has it.
    pub fn saved(settings: &v2::ServerSettings) -> PartyProfile {
        PartyProfile {
            name: settings.name.clone(),
            description: settings.description.clone(),
        }
    }

    /// The texts of the two fields, for a party that has `saved`.
    pub fn fields(&self, saved: &PartyProfile) -> PartyProfile {
        let shown = |typed: &Typed, saved: &str| typed.text().unwrap_or(saved).to_owned();
        PartyProfile {
            name: shown(&self.name, &saved.name),
            description: shown(&self.description, &saved.description),
        }
    }

    /// Looks at what was typed while a save is under way.
    pub fn look(&mut self, saved: &PartyProfile) {
        self.name.look(&saved.name, party_name_kept);
        self.description.look(&saved.description, description_kept);
    }

    /// Lets go of what the party has by now.
    pub fn settle(&mut self, saved: &PartyProfile) {
        self.name.settle(&saved.name, party_name_kept);
        self.description
            .settle(&saved.description, description_kept);
    }
}
