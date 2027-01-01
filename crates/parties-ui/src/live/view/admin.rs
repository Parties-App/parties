//! What only the window knows of the settings of a party.

use std::collections::BTreeMap;

use parties_core::Table;
use parties_proto::v2;

use super::{
    Awaited, ChannelDraft, PartyPages, PluginsView, ProfileDraft, ReportsView, RoleDraft,
    SaveEnded, Saves,
};
use crate::model::{
    AdminChannel, AuditFilter, CodeFilter, MemberFilter, NewJoinCode, RoleId, role_name_kept,
};

/// The window's own part of the party settings.
#[derive(Clone, Debug, PartialEq)]
pub struct AdminView {
    pub profile: ProfileDraft,
    /// The text of the field, as its input holds it.
    pub member_search: String,
    /// The role in the editor, and what the user changed on it.
    pub role_draft: Option<RoleDraft>,
    /// What the user typed into the name field of the role editor since the
    /// last turn: from then on it is a change of the draft.
    pub role_name_typed: Option<String>,
    /// The role that the user is making.
    pub awaited_role: Awaited<RoleId>,
    /// The roles as the last turn had them: where the role in the editor
    /// stood is known when it goes.
    pub roles_before: Table<u64, v2::Role>,
    pub member_filter: MemberFilter,
    pub role_filter: Option<RoleId>,
    /// The member whose menu is open on the Members page.
    pub member_menu: Option<u64>,
    pub code_filter: CodeFilter,
    /// The join code that was just created, shown in full this once.
    pub created: Option<NewJoinCode>,
    pub audit_filter: AuditFilter,
    /// The channel in the editor of the Channels page.
    pub channel: Option<AdminChannel>,
    /// What the user typed into its fields.
    pub channel_texts: ChannelDraft,
    /// The channel that the user is making.
    pub awaited_channel: Awaited<AdminChannel>,
    /// The role whose overrides the Channels page shows.
    pub override_target: Option<RoleId>,
    /// Roles the user added to the overrides of the channel in the editor
    /// that do not override anything there yet.
    pub extra_overrides: Vec<RoleId>,
    /// The member whose permission the Channels page explains; the user
    /// themself while nobody else was picked.
    pub effective_member: Option<u64>,
    /// The rows the bulk requests brought, by party.
    pub pages: BTreeMap<u64, PartyPages>,
    pub saves: Saves,
    pub reports: ReportsView,
    pub plugins: PluginsView,
}

impl Default for AdminView {
    fn default() -> Self {
        Self {
            profile: ProfileDraft::default(),
            member_search: String::new(),
            role_draft: None,
            role_name_typed: None,
            awaited_role: Awaited::default(),
            roles_before: Table::default(),
            member_filter: MemberFilter::All,
            role_filter: None,
            member_menu: None,
            code_filter: CodeFilter::All,
            created: None,
            audit_filter: AuditFilter::All,
            channel: None,
            channel_texts: ChannelDraft::default(),
            awaited_channel: Awaited::default(),
            override_target: None,
            extra_overrides: Vec::new(),
            effective_member: None,
            pages: BTreeMap::new(),
            saves: Saves::default(),
            reports: ReportsView::default(),
            plugins: PluginsView::default(),
        }
    }
}

impl AdminView {
    /// A save of the party in front is over: the field that it was of knows.
    pub fn save_ended(&mut self, end: &SaveEnded) {
        let SaveEnded { save, is_taken, .. } = *end;
        self.profile.save_ended(save, is_taken);
        self.channel_texts.save_ended(save, is_taken);
        if let Some(draft) = &mut self.role_draft {
            draft.name.save_ended(save, is_taken, role_name_kept);
        }
    }

    /// A member of `party` whom the session does not mirror, as a list of
    /// the settings brought them.
    pub fn listed_member(&self, party: u64, user: u64) -> Option<&v2::Member> {
        let listed = self.pages.get(&party);
        let listed = listed.and_then(|pages| pages.members.get(&user));
        let reports = self.reports.page.as_ref();
        let reports = reports.filter(|page| page.party == party);
        listed.or_else(|| reports.and_then(|page| page.people.get(&user)))
    }
}
