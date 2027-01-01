use parties_proto::v2;

use super::Typed;
use crate::live::effect::SettingsSave;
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

    /// Lets go of what the party has by now.
    pub fn follow(&mut self, saved: &PartyProfile) {
        self.name.follow(&saved.name, party_name_kept);
        self.description
            .follow(&saved.description, description_kept);
    }

    pub fn save_ended(&mut self, save: SettingsSave, is_taken: bool) {
        self.name.save_ended(save, is_taken, party_name_kept);
        self.description
            .save_ended(save, is_taken, description_kept);
    }
}
