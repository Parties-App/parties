//! The texts of the party's settings that a text input owns.

use crate::model::PartyAdmin;

/// The texts of the party's settings that a text input owns, one value per
/// field: the strings themselves, or the signals that hold them.
#[derive(Clone, Debug, PartialEq)]
pub struct AdminTexts<T> {
    /// The party name and description of Overview.
    pub name: T,
    pub description: T,
    /// The name of the role in the role editor.
    pub role_name: T,
    /// The search of the Members page.
    pub member_search: T,
    /// The note of the join code that was just created.
    pub code_note: T,
    /// The name and topic of the channel in the channel editor.
    pub channel_name: T,
    pub channel_topic: T,
}

impl AdminTexts<String> {
    pub(super) fn of(admin: &PartyAdmin) -> Self {
        Self {
            name: admin.name.clone(),
            description: admin.description.clone(),
            role_name: admin.roles.draft.name.clone(),
            member_search: admin.members.search.clone(),
            code_note: admin
                .join_codes
                .created
                .as_ref()
                .map(|created| created.note.clone())
                .unwrap_or_default(),
            channel_name: admin.channels.name.clone(),
            channel_topic: admin.channels.topic.clone(),
        }
    }

    /// `admin` with these texts in their fields.
    pub(super) fn write_to(self, mut admin: PartyAdmin) -> PartyAdmin {
        admin.name = self.name;
        admin.description = self.description;
        admin.roles.draft.name = self.role_name;
        admin.members.search = self.member_search;
        if let Some(created) = &mut admin.join_codes.created {
            created.note = self.code_note;
        }
        admin.channels.name = self.channel_name;
        admin.channels.topic = self.channel_topic;
        admin
    }
}

impl<T> AdminTexts<T> {
    pub(super) fn as_ref(&self) -> AdminTexts<&T> {
        AdminTexts {
            name: &self.name,
            description: &self.description,
            role_name: &self.role_name,
            member_search: &self.member_search,
            code_note: &self.code_note,
            channel_name: &self.channel_name,
            channel_topic: &self.channel_topic,
        }
    }

    pub(super) fn map<U>(self, mut f: impl FnMut(T) -> U) -> AdminTexts<U> {
        AdminTexts {
            name: f(self.name),
            description: f(self.description),
            role_name: f(self.role_name),
            member_search: f(self.member_search),
            code_note: f(self.code_note),
            channel_name: f(self.channel_name),
            channel_topic: f(self.channel_topic),
        }
    }

    pub(super) fn zip<U>(self, other: AdminTexts<U>) -> AdminTexts<(T, U)> {
        AdminTexts {
            name: (self.name, other.name),
            description: (self.description, other.description),
            role_name: (self.role_name, other.role_name),
            member_search: (self.member_search, other.member_search),
            code_note: (self.code_note, other.code_note),
            channel_name: (self.channel_name, other.channel_name),
            channel_topic: (self.channel_topic, other.channel_topic),
        }
    }
}

/// The stored settings with what the toolkit holds itself: the texts of
/// the fields, and whether the menu of a member is still open.
pub(super) fn admin_now(
    stored: PartyAdmin,
    texts: AdminTexts<String>,
    menu_open: bool,
) -> PartyAdmin {
    let mut admin = texts.write_to(stored);
    if !menu_open {
        admin.members.menu = None;
    }
    admin
}
