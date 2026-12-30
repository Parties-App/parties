//! What the audit log says of an action.

use parties_proto::v2::{AuditAction, AuditChange};

use crate::model::AuditCategory;
use crate::msg;

/// What an audit action reads as after the actor's name, and its category.
/// `target` is the name the entry recorded, which may be empty, and
/// `changes` what it says of the outcome of a report, and of whether a
/// plugin was turned on.
pub(super) fn audit_words(
    action: Result<AuditAction, ()>,
    target: &str,
    changes: &[AuditChange],
) -> (String, AuditCategory) {
    use AuditAction as A;
    use AuditCategory as C;
    let named = |named: fn(&str) -> String, unnamed: fn() -> &'static str| {
        if target.is_empty() {
            unnamed().to_owned()
        } else {
            named(target)
        }
    };
    match action {
        Ok(A::ServerUpdated) => (msg::audit_settings().to_owned(), C::Channels),
        Ok(A::OwnershipClaimed) => (msg::audit_claimed().to_owned(), C::Members),
        Ok(A::ChannelCreated) => (
            named(
                msg::audit_channel_created,
                msg::audit_channel_created_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::ChannelUpdated) => (
            named(msg::audit_channel_edited, msg::audit_channel_edited_unnamed),
            C::Channels,
        ),
        Ok(A::ChannelDeleted) => (
            named(
                msg::audit_channel_deleted,
                msg::audit_channel_deleted_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::ChannelsReordered) => (msg::audit_channels_reordered().to_owned(), C::Channels),
        Ok(A::OverwriteSet) => (
            named(
                msg::audit_overrides_changed,
                msg::audit_overrides_changed_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::OverwriteDeleted) => (
            named(
                msg::audit_override_removed,
                msg::audit_override_removed_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::ChannelPermissionsSynced) => (
            named(
                msg::audit_permissions_synced,
                msg::audit_permissions_synced_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::RoleCreated) => (
            named(msg::audit_role_created, msg::audit_role_created_unnamed),
            C::Roles,
        ),
        Ok(A::RoleUpdated) => (
            named(msg::audit_role_edited, msg::audit_role_edited_unnamed),
            C::Roles,
        ),
        Ok(A::RoleDeleted) => (
            named(msg::audit_role_deleted, msg::audit_role_deleted_unnamed),
            C::Roles,
        ),
        Ok(A::RolesReordered) => (msg::audit_roles_reordered().to_owned(), C::Roles),
        Ok(A::RoleAssigned) => (
            named(msg::audit_role_given, msg::audit_role_given_unnamed),
            C::Roles,
        ),
        Ok(A::RoleRevoked) => (
            named(msg::audit_role_taken, msg::audit_role_taken_unnamed),
            C::Roles,
        ),
        Ok(A::MemberKicked) => (
            named(msg::audit_kicked, msg::audit_kicked_unnamed),
            C::Members,
        ),
        Ok(A::MemberLeft) => (msg::audit_left().to_owned(), C::Members),
        Ok(A::MemberBanned) => (
            named(msg::audit_banned, msg::audit_banned_unnamed),
            C::Members,
        ),
        Ok(A::MemberUnbanned) => (
            named(msg::audit_unbanned, msg::audit_unbanned_unnamed),
            C::Members,
        ),
        Ok(A::MemberTimedOut) => (
            named(msg::audit_timed_out, msg::audit_timed_out_unnamed),
            C::Members,
        ),
        Ok(A::MemberTimeoutEnded) => (
            named(msg::audit_timeout_ended, msg::audit_timeout_ended_unnamed),
            C::Members,
        ),
        Ok(A::NicknameChanged) => (
            named(msg::audit_nickname, msg::audit_nickname_unnamed),
            C::Members,
        ),
        Ok(A::PictureRemoved) => (
            named(msg::audit_picture, msg::audit_picture_unnamed),
            C::Members,
        ),
        Ok(A::MemberServerMuted) => (
            named(msg::audit_server_mute, msg::audit_server_mute_unnamed),
            C::Members,
        ),
        Ok(A::MemberServerDeafened) => (
            named(msg::audit_server_deafen, msg::audit_server_deafen_unnamed),
            C::Members,
        ),
        Ok(A::MemberMoved) => (
            named(msg::audit_moved, msg::audit_moved_unnamed),
            C::Members,
        ),
        Ok(A::MemberDisconnected) => (
            named(msg::audit_disconnected, msg::audit_disconnected_unnamed),
            C::Members,
        ),
        Ok(A::MessageDeleted) => (msg::audit_message_deleted().to_owned(), C::Members),
        Ok(A::MessagePinned) => (msg::audit_message_pinned().to_owned(), C::Members),
        Ok(A::MessageUnpinned) => (msg::audit_message_unpinned().to_owned(), C::Members),
        Ok(A::JoinCodeCreated) => (msg::audit_code_created().to_owned(), C::JoinCodes),
        Ok(A::JoinCodeRedeemed) => (msg::audit_code_used().to_owned(), C::JoinCodes),
        Ok(A::JoinCodeRevoked) => (msg::audit_code_revoked().to_owned(), C::JoinCodes),
        Ok(A::JoinLockout) => (msg::audit_lockout().to_owned(), C::JoinCodes),
        Ok(A::ReportSettled) => (report_settled(changes).to_owned(), C::Members),
        Ok(A::PluginInstalled) => (
            named(
                msg::audit_plugin_installed,
                msg::audit_plugin_installed_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginApproved) => (
            named(
                msg::audit_plugin_approved,
                msg::audit_plugin_approved_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginConfigured) => (
            named(
                msg::audit_plugin_configured,
                msg::audit_plugin_configured_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginChannelsSet) => (
            named(
                msg::audit_plugin_channels,
                msg::audit_plugin_channels_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginEnabled) if turned_on(changes) => (
            named(
                msg::audit_plugin_turned_on,
                msg::audit_plugin_turned_on_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginEnabled) => (
            named(
                msg::audit_plugin_turned_off,
                msg::audit_plugin_turned_off_unnamed,
            ),
            C::Channels,
        ),
        Ok(A::PluginRemoved) => (
            named(msg::audit_plugin_removed, msg::audit_plugin_removed_unnamed),
            C::Channels,
        ),
        Ok(A::Unspecified) | Err(()) => (msg::audit_unknown().to_owned(), C::Members),
    }
}

/// How a report was settled. A server may name an outcome that this version
/// does not know.
fn report_settled(changes: &[AuditChange]) -> &'static str {
    let outcome = changes.iter().find(|change| change.field == "outcome");
    match outcome.map(|change| change.after.as_str()) {
        Some("dealt_with") => msg::audit_report_dealt_with(),
        Some("dismissed") => msg::audit_report_dismissed(),
        _ => msg::audit_report_settled(),
    }
}

/// Whether a plugin was turned on. The server turns off one whose package is
/// missing.
fn turned_on(changes: &[AuditChange]) -> bool {
    let mut enabled = changes.iter().filter(|change| change.field == "enabled");
    enabled.any(|change| change.after == "true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settled_report_says_what_became_of_it() {
        let words = |outcome: &str| {
            let change = AuditChange {
                field: "outcome".to_owned(),
                after: outcome.to_owned(),
                ..AuditChange::default()
            };
            audit_words(Ok(AuditAction::ReportSettled), "", &[change]).0
        };
        assert_eq!(words("dealt_with"), "settled a report as dealt with");
        assert_eq!(words("dismissed"), "settled a report: nothing to do");
        assert_eq!(words("something new"), "settled a report");
    }

    #[test]
    fn a_plugin_is_said_to_be_turned_on_or_off() {
        let words = |after: &str, target: &str| {
            let change = AuditChange {
                field: "enabled".to_owned(),
                after: after.to_owned(),
                ..AuditChange::default()
            };
            audit_words(Ok(AuditAction::PluginEnabled), target, &[change]).0
        };
        let shown = |text: String| text.replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(
            shown(words("true", "org.example.music")),
            "turned org.example.music on"
        );
        assert_eq!(words("false", ""), "turned a plugin off");
    }
}
