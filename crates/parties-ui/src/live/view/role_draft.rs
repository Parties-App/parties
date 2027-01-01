//! What the user changed on a role and did not save.

use parties_perm::Permissions;
use parties_proto::v2;

use crate::model::{Role, RoleColor, RoleId, role_name_kept};

/// What the user changed on the role in the editor, each thing by itself.
/// Everything else is as the party has it: what somebody else changes
/// meanwhile shows, and no save takes it back. Where both changed the same,
/// it is as the user wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleDraft {
    pub id: RoleId,
    pub name: Option<String>,
    /// `name` is another spelling of what the party has: no change, and it
    /// goes when the party has another name.
    name_is_kept: bool,
    pub color: Option<RoleColor>,
    pub hoisted: Option<bool>,
    pub mentionable: Option<bool>,
    turned_on: Permissions,
    turned_off: Permissions,
}

impl RoleDraft {
    /// A role in the editor, and nothing changed on it.
    pub fn new(id: RoleId) -> Self {
        Self {
            id,
            name: None,
            name_is_kept: false,
            color: None,
            hoisted: None,
            mentionable: None,
            turned_on: Permissions::EMPTY,
            turned_off: Permissions::EMPTY,
        }
    }

    pub fn set_name(&mut self, name: String) {
        self.name = Some(name);
        self.name_is_kept = false;
    }

    pub fn set_permission(&mut self, permission: Permissions, on: bool) {
        self.turned_on -= permission;
        self.turned_off -= permission;
        if on {
            self.turned_on |= permission;
        } else {
            self.turned_off |= permission;
        }
    }

    /// The role as the party has it, with what the user changed on it. A
    /// permission that this version does not know stays as it is.
    pub fn on(&self, now: Role) -> Role {
        Role {
            name: self.name.clone().unwrap_or(now.name),
            color: self.color.unwrap_or(now.color),
            hoisted: self.hoisted.unwrap_or(now.hoisted),
            mentionable: self.mentionable.unwrap_or(now.mentionable),
            permissions: (now.permissions | self.turned_on) - self.turned_off,
            ..now
        }
    }

    /// Lets go of every change that the party has by now, so that the editor
    /// follows it from then on.
    pub fn settle(&mut self, now: &v2::Role, color: RoleColor) {
        self.settle_name(&now.name);
        self.color.take_if(|wanted| *wanted == color);
        self.hoisted.take_if(|on| *on == now.hoisted);
        self.mentionable.take_if(|on| *on == now.mentionable);
        let permissions = Permissions::from_bits_truncate(now.permissions);
        self.turned_on -= permissions;
        self.turned_off &= permissions;
    }

    /// The field keeps what was typed while the party would keep the same: a
    /// space at the end may be the one before the next word.
    fn settle_name(&mut self, now: &str) {
        let is_kept = |name: &String| role_name_kept(name) == now;
        let was_kept = core::mem::replace(
            &mut self.name_is_kept,
            self.name.as_ref().is_some_and(is_kept),
        );
        let is_over = |name: &String| name == now || (was_kept && !is_kept(name));
        self.name.take_if(|name| is_over(name));
    }
}
