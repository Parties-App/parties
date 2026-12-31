//! The page "Channels" of the settings of a party.

use parties_perm::Permissions;

use super::{Avatar, ChannelId, RoleId, RoomId};
use crate::msg;

/// A channel of the party, as the Channels page names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdminChannel {
    Voice(RoomId),
    Text(ChannelId),
}

/// The Channels page: the channel in the editor and its overrides.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelSettings {
    pub selected: AdminChannel,
    /// The texts in the name and topic fields.
    pub name: String,
    pub topic: String,
    /// "No limit". Voice rooms only.
    pub user_limit: String,
    /// How many people are in the room right now.
    pub people_now: u32,
    /// The roles that have overrides in this channel. `everyone` leads and
    /// is always there.
    pub overrides: Vec<ChannelOverride>,
    /// The role whose overrides the page shows.
    pub target: RoleId,
    pub effective: EffectiveCheck,
}

impl ChannelSettings {
    /// The overrides of the role in view.
    pub fn current(&self) -> Option<&ChannelOverride> {
        self.overrides
            .iter()
            .find(|entry| entry.role == self.target)
    }
}

/// What a channel changes for one role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelOverride {
    pub role: RoleId,
    pub allow: Permissions,
    pub deny: Permissions,
}

impl ChannelOverride {
    pub fn state(&self, permission: Permissions) -> OverrideState {
        if self.deny.contains(permission) {
            OverrideState::Deny
        } else if self.allow.contains(permission) {
            OverrideState::Allow
        } else {
            OverrideState::Inherit
        }
    }

    pub fn set(&mut self, permission: Permissions, state: OverrideState) {
        self.allow -= permission;
        self.deny -= permission;
        match state {
            OverrideState::Deny => self.deny |= permission,
            OverrideState::Inherit => {}
            OverrideState::Allow => self.allow |= permission,
        }
    }

    /// How many of `shown` this override decides.
    pub fn overridden(&self, shown: Permissions) -> u32 {
        ((self.allow | self.deny) & shown).count()
    }
}

/// What a channel says about one permission of one role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideState {
    Deny,
    /// The role's own permission decides.
    Inherit,
    Allow,
}

impl OverrideState {
    pub const ALL: [OverrideState; 3] = [Self::Deny, Self::Inherit, Self::Allow];

    pub fn label(self) -> &'static str {
        match self {
            Self::Deny => msg::override_deny(),
            Self::Inherit => msg::override_inherit(),
            Self::Allow => msg::override_allow(),
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Inherit => "inherit",
            Self::Allow => "allow",
        }
    }
}

/// What one member may do in the channel, and which rule decided it.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveCheck {
    pub member: String,
    pub avatar: Avatar,
    /// The permission that is checked, by its name on the page: "Speak".
    pub permission: String,
    pub allowed: bool,
    /// "Decided by the everyone override in this channel".
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_holds_one_state_per_permission() {
        let mut entry = ChannelOverride {
            role: RoleId(1),
            allow: Permissions::EMPTY,
            deny: Permissions::EMPTY,
        };
        entry.set(Permissions::SPEAK, OverrideState::Allow);
        assert_eq!(entry.state(Permissions::SPEAK), OverrideState::Allow);
        entry.set(Permissions::SPEAK, OverrideState::Deny);
        assert_eq!(entry.state(Permissions::SPEAK), OverrideState::Deny);
        assert!(!entry.allow.contains(Permissions::SPEAK));
        assert_eq!(entry.overridden(Permissions::VOICE_VIDEO), 1);
        entry.set(Permissions::SPEAK, OverrideState::Inherit);
        assert_eq!(entry.state(Permissions::SPEAK), OverrideState::Inherit);
        assert_eq!(entry.overridden(Permissions::ALL), 0);
    }
}
