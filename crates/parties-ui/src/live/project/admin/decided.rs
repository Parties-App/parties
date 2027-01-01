//! Why a member may do something in a channel, or may not.

use parties_perm::Permissions;
use parties_proto::v2::{self, overwrite::Target};

use crate::live::source::PartyData;
use crate::msg;

/// Which rule decided a permission of a member in a channel, in words. It
/// names the first rule of the resolution order that agrees with the
/// outcome; when none does, it says only whose roles decided.
pub(super) fn explain(
    data: &PartyData,
    member: &v2::Member,
    channel: &v2::Channel,
    permission: Permissions,
    allowed: bool,
    now_ms: i64,
) -> String {
    let name = PartyData::name_of(member);
    if data.owner_id != 0 && member.user_id == data.owner_id {
        return msg::decided_by_owning().to_owned();
    }
    let held: Vec<&v2::Role> = data
        .roles_by_rank()
        .into_iter()
        .filter(|role| role.id == data.everyone_role_id || member.role_ids.contains(&role.id))
        .collect();
    let grants = |role: &v2::Role, bits: Permissions| {
        Permissions::from_bits_truncate(role.permissions).contains(bits)
    };
    if let Some(role) = held
        .iter()
        .find(|role| grants(role, Permissions::ADMINISTRATOR))
    {
        return msg::decided_by_administrator(&role.name);
    }
    if !allowed
        && member.timeout_until_ms != 0
        && u64::try_from(now_ms).unwrap_or(0) < member.timeout_until_ms
    {
        return msg::decided_by_timeout(name);
    }
    // An override decides when it says what the outcome is.
    let says = |overwrite: &v2::Overwrite| {
        let mask = if allowed {
            overwrite.allow
        } else {
            overwrite.deny
        };
        Permissions::from_bits_truncate(mask).contains(permission)
    };
    let of = |target: Target| {
        channel
            .overwrites
            .iter()
            .find(|overwrite| overwrite.target == Some(target))
            .filter(|overwrite| says(overwrite))
    };
    if of(Target::UserId(member.user_id)).is_some() {
        return msg::decided_by_member_override(name);
    }
    for role in &held {
        if role.id != data.everyone_role_id && of(Target::RoleId(role.id)).is_some() {
            return msg::decided_by_role_override(&role.name);
        }
    }
    if of(Target::RoleId(data.everyone_role_id)).is_some() {
        return msg::decided_by_everyone_override().to_owned();
    }
    if allowed {
        match held.iter().find(|role| grants(role, permission)) {
            Some(role) if role.id == data.everyone_role_id => msg::decided_by_everyone().to_owned(),
            Some(role) => msg::decided_by_role(&role.name),
            None => msg::decided_by_roles(name),
        }
    } else if held.iter().any(|role| grants(role, permission)) {
        msg::decided_by_roles(name)
    } else {
        msg::decided_by_none(name)
    }
}
