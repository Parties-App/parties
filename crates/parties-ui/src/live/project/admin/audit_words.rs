//! What the audit log says of an action.

use parties_proto::v2::AuditAction;

use crate::model::AuditCategory;
use crate::msg;

/// What an audit action reads as after the actor's name, and its category.
/// `target` is the name the entry recorded, which may be empty.
pub(super) fn audit_words(
    action: Result<AuditAction, ()>,
    target: &str,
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
        Ok(A::ReportSettled) => (msg::audit_report_settled().to_owned(), C::Members),
        Ok(A::Unspecified) | Err(()) => (msg::audit_unknown().to_owned(), C::Members),
    }
}
