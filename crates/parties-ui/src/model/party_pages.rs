//! The pages of the settings of a party, and what of them is open to the
//! user.

use super::{Delivery, Message};
use crate::msg;

/// The most open reports their chip counts one by one.
const MOST_COUNTED: u32 = 99;

/// The pages of the party settings, in the order of their navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PartySettingsPage {
    #[default]
    Overview,
    Channels,
    Roles,
    Members,
    Plugins,
    JoinCodes,
    Reports,
    Bans,
    AuditLog,
}

impl PartySettingsPage {
    pub const ALL: [PartySettingsPage; 9] = [
        Self::Overview,
        Self::Channels,
        Self::Roles,
        Self::Members,
        Self::Plugins,
        Self::JoinCodes,
        Self::Reports,
        Self::Bans,
        Self::AuditLog,
    ];

    /// The name in the navigation.
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => msg::party_page_overview(),
            Self::Channels => msg::party_page_channels(),
            Self::Roles => msg::party_page_roles(),
            Self::Members => msg::party_page_members(),
            Self::Plugins => msg::party_page_plugins(),
            Self::JoinCodes => msg::party_page_codes(),
            Self::Reports => msg::reports_title(),
            Self::Bans => msg::party_page_bans(),
            Self::AuditLog => msg::party_page_audit(),
        }
    }

    /// The title of the page. The audit log lists the bans under it.
    pub fn title(self) -> &'static str {
        match self {
            Self::AuditLog => msg::party_page_audit_title(),
            _ => self.label(),
        }
    }

    /// The line under the title.
    pub fn summary(self) -> &'static str {
        match self {
            Self::Overview => msg::party_page_overview_summary(),
            Self::Channels => msg::party_page_channels_summary(),
            Self::Roles => msg::party_page_roles_summary(),
            Self::Members => msg::party_page_members_summary(),
            Self::Plugins => msg::party_page_plugins_summary(),
            Self::JoinCodes => msg::party_page_codes_summary(),
            Self::Reports => msg::reports_summary(),
            Self::Bans => msg::party_page_bans_summary(),
            Self::AuditLog => msg::party_page_audit_summary(),
        }
    }

    /// A short name for element ids: "join-codes".
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Channels => "channels",
            Self::Roles => "roles",
            Self::Members => "members",
            Self::Plugins => "plugins",
            Self::JoinCodes => "join-codes",
            Self::Reports => "reports",
            Self::Bans => "bans",
            Self::AuditLog => "audit-log",
        }
    }
}

/// What the user may see and do in the settings of the party in view, as
/// the session mirrors the permissions: a page without its permission is
/// not offered, and a list the party refused says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    /// The pages the user may open, in the order of the navigation. None:
    /// the party menu offers no settings.
    pub pages: Vec<PartySettingsPage>,
    /// Whether the user may create join codes.
    pub create_codes: bool,
    /// Whether the user may add, rename, move and delete channels.
    pub manage_channels: bool,
    /// The pages whose list the party refused to send.
    pub refused: Vec<PartySettingsPage>,
    /// Whether the party takes reports: a server without the feature is
    /// offered none.
    pub takes_reports: bool,
    /// The reports nobody has settled yet, for who may read them; else 0.
    pub open_reports: u32,
}

impl Access {
    /// Every page and every action, nothing refused: an owner's.
    pub fn all() -> Self {
        Self {
            pages: PartySettingsPage::ALL.to_vec(),
            create_codes: true,
            manage_channels: true,
            refused: Vec::new(),
            takes_reports: true,
            open_reports: 0,
        }
    }

    /// Nothing: a member without a permission of the settings.
    pub const fn none() -> Self {
        Self {
            pages: Vec::new(),
            create_codes: false,
            manage_channels: false,
            refused: Vec::new(),
            takes_reports: false,
            open_reports: 0,
        }
    }

    pub fn opens(&self, page: PartySettingsPage) -> bool {
        self.pages.contains(&page)
    }

    /// Whether the user may read what members reported.
    pub fn reads_reports(&self) -> bool {
        let page = PartySettingsPage::Reports;
        self.opens(page) && !self.refused(page)
    }

    /// Whether the party refused the list of `page`.
    pub fn refused(&self, page: PartySettingsPage) -> bool {
        self.refused.contains(&page)
    }

    /// Whether the user can report `message`: one a person other than them
    /// wrote, and that the party has. What the server wrote is no message
    /// but a line of the chat, and a plugin is nobody.
    pub fn reports_message(&self, message: &Message) -> bool {
        self.takes_reports
            && !message.mine
            && !message.by_plugin()
            && message.delivery == Delivery::Sent
    }

    /// Whether the user can report a member, who may be themself.
    pub const fn reports_member(&self, is_self: bool) -> bool {
        self.takes_reports && !is_self
    }

    /// The number of open reports as its chip says it; `None` without one.
    pub fn open_reports_label(&self) -> Option<String> {
        match self.open_reports {
            0 => None,
            count if count > MOST_COUNTED => Some(format!("{MOST_COUNTED}+")),
            count => Some(count.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_own_slug() {
        let mut slugs: Vec<_> = PartySettingsPage::ALL
            .iter()
            .map(|page| page.slug())
            .collect();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), PartySettingsPage::ALL.len());
    }
}
