//! The audit log as the command line names it: what an entry is about, and
//! what was done.

use parties_proto::v2;

use super::id;
use crate::command::AuditTargetFilter;

/// The kinds of thing an audit entry can be about, with their names on the
/// command line and in the output.
pub const AUDIT_TARGET_KINDS: [(v2::AuditTargetKind, &str); 9] = [
    (v2::AuditTargetKind::Server, "server"),
    (v2::AuditTargetKind::Channel, "channel"),
    (v2::AuditTargetKind::Role, "role"),
    (v2::AuditTargetKind::Member, "member"),
    (v2::AuditTargetKind::Message, "message"),
    (v2::AuditTargetKind::JoinCode, "join_code"),
    (v2::AuditTargetKind::Ban, "ban"),
    (v2::AuditTargetKind::Report, "report"),
    (v2::AuditTargetKind::Plugin, "plugin"),
];

/// Reads the target filter of the audit log: `KIND` or `KIND:ID`.
///
/// # Errors
///
/// A sentence for the user.
pub fn audit_target(text: &str) -> Result<AuditTargetFilter, String> {
    let (kind, target) = match text.split_once(':') {
        Some((kind, target)) => (kind, Some(target)),
        None => (text, None),
    };
    let kind = AUDIT_TARGET_KINDS
        .iter()
        .find(|(_, name)| *name == kind)
        .map(|(kind, _)| *kind)
        .ok_or_else(|| {
            format!(
                "a target is KIND or KIND:ID, and the kinds are {}",
                AUDIT_TARGET_KINDS.map(|(_, name)| name).join(", ")
            )
        })?;
    let id = match target {
        None => 0,
        Some(target) => id(target)?,
    };
    Ok(AuditTargetFilter { kind, id })
}

/// The prefix of the names of audit actions in the schema.
const AUDIT_ACTION_PREFIX: &str = "AUDIT_ACTION_";

/// The name of an audit action on the command line and in the output:
/// the name of the schema in lower case, without its prefix
/// (`member_kicked`).
#[must_use]
pub fn audit_action_name(action: v2::AuditAction) -> String {
    action
        .as_str_name()
        .strip_prefix(AUDIT_ACTION_PREFIX)
        .unwrap_or_else(|| action.as_str_name())
        .to_ascii_lowercase()
}

/// Every audit action this version knows, in the order of the schema.
#[must_use]
pub fn audit_actions() -> Vec<v2::AuditAction> {
    // The numbers of the schema are grouped below 100.
    (1..100)
        .filter_map(|number| v2::AuditAction::try_from(number).ok())
        .collect()
}

/// Reads an audit action by its name.
///
/// # Errors
///
/// A sentence for the user.
pub fn audit_action(text: &str) -> Result<v2::AuditAction, String> {
    let name = format!("{AUDIT_ACTION_PREFIX}{}", text.to_ascii_uppercase());
    match v2::AuditAction::from_str_name(&name) {
        Some(action) if action != v2::AuditAction::Unspecified => Ok(action),
        _ => Err(format!(
            "not an audit action; the actions are {}",
            audit_actions()
                .into_iter()
                .map(audit_action_name)
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_filters_are_read() {
        assert_eq!(
            audit_target("member:42"),
            Ok(AuditTargetFilter {
                kind: v2::AuditTargetKind::Member,
                id: 42
            })
        );
        assert_eq!(
            audit_target("join_code"),
            Ok(AuditTargetFilter {
                kind: v2::AuditTargetKind::JoinCode,
                id: 0
            })
        );
        assert!(
            audit_target("user:42")
                .expect_err("refused")
                .contains("join_code")
        );
        assert!(audit_target("member:0").is_err());

        assert_eq!(
            audit_action("member_kicked"),
            Ok(v2::AuditAction::MemberKicked)
        );
        assert_eq!(
            audit_action("ROLE_CREATED"),
            Ok(v2::AuditAction::RoleCreated)
        );
        assert!(audit_action("unspecified").is_err());
        assert!(
            audit_action("kicked")
                .expect_err("refused")
                .contains("member_kicked")
        );
        for action in audit_actions() {
            assert_eq!(audit_action(&audit_action_name(action)), Ok(action));
        }
        assert!(audit_actions().len() >= 30);
    }
}
