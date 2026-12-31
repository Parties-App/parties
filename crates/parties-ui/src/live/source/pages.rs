//! Which pages of the party settings the user may open.

use parties_perm::Permissions;

use super::PartyData;
use crate::model::PartySettingsPage;

impl PartyData {
    /// Whether the user reads what members report: the party takes reports
    /// and the user has the permission.
    pub fn reads_reports(&self) -> bool {
        self.reports.taken && self.may(Permissions::MANAGE_REPORTS)
    }

    /// Whether the user manages the plugins: the server has them, and the user
    /// has the permission.
    pub fn manages_plugins(&self) -> bool {
        self.plugins.offered && self.may(Permissions::MANAGE_SERVER)
    }

    /// The pages of the party settings the user may open: each needs the
    /// permission its changes need, or its list does.
    pub fn settings_pages(&self) -> Vec<PartySettingsPage> {
        let needs = |page: PartySettingsPage| match page {
            PartySettingsPage::Overview | PartySettingsPage::Plugins => Permissions::MANAGE_SERVER,
            PartySettingsPage::Channels => {
                Permissions::MANAGE_CHANNELS.union(Permissions::MANAGE_ROLES)
            }
            PartySettingsPage::Roles => Permissions::MANAGE_ROLES,
            PartySettingsPage::Members => Permissions::MANAGE_ROLES
                .union(Permissions::MANAGE_NICKNAMES)
                .union(Permissions::MUTE_MEMBERS)
                .union(Permissions::KICK_MEMBERS)
                .union(Permissions::BAN_MEMBERS),
            PartySettingsPage::JoinCodes => {
                Permissions::CREATE_JOIN_CODES.union(Permissions::MANAGE_JOIN_CODES)
            }
            PartySettingsPage::Reports => Permissions::MANAGE_REPORTS,
            PartySettingsPage::Bans => Permissions::BAN_MEMBERS,
            PartySettingsPage::AuditLog => Permissions::VIEW_AUDIT_LOG,
        };
        PartySettingsPage::ALL
            .into_iter()
            .filter(|page| match page {
                PartySettingsPage::Reports => self.reports.taken,
                PartySettingsPage::Plugins => self.plugins.offered,
                _ => true,
            })
            .filter(|page| needs(*page).iter().any(|permission| self.may(permission)))
            .collect()
    }
}
