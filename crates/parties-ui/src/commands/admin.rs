//! What the settings of a party ask for, for who may change them.

use parties_perm::Permissions;

use crate::model::{
    AdminChannel, AuditFilter, CodeFilter, MemberFilter, OverrideState, RoleColor, RoleId, RoomId,
    UserId,
};

impl From<AdminCommand> for super::Command {
    fn from(command: AdminCommand) -> Self {
        Self::Admin(command)
    }
}

/// What the settings of a party ask for. The party is the one in view.
#[derive(Clone, Debug, PartialEq)]
pub enum AdminCommand {
    /// Choose a new picture for the party: a file, then the dialog that
    /// cuts it to a square.
    ChangePartyPicture,
    /// Go back to a party without a picture.
    RemovePartyPicture,
    /// Copy the fingerprint of the party's key.
    CopyPartyKey,
    /// Take the party name and description fields as the party's. Nothing
    /// happens while the party would refuse one of them: the page says why.
    CommitPartyProfile,
    /// Put the name and the description back as the party has them.
    ResetPartyProfile,
    /// Copy the address of the party.
    CopyPartyAddress,
    /// Put a role into the role editor. Unsaved changes of the role that
    /// was there are dropped.
    SelectRole(RoleId),
    /// Give the role in the editor a colour.
    SetRoleColor(RoleColor),
    /// List the holders of the role in the editor under their own heading.
    SetRoleHoisted(bool),
    /// Let anyone mention the role in the editor.
    SetRoleMentionable(bool),
    /// Turn one permission of the role in the editor on or off.
    SetRolePermission(Permissions, bool),
    /// Drop the unsaved changes of the role editor.
    ResetRole,
    /// Save the role editor: the name field and every change.
    SaveRole,
    /// Add a role above `everyone` and put it into the editor.
    NewRole,
    /// Ask before the role in the editor is deleted.
    DeleteRole,
    /// Move a role one place up in the order of the roles, or one down. A
    /// role outranks the roles under it.
    MoveRole { role: RoleId, up: bool },
    /// Take a role away from a member who holds it.
    RemoveRoleHolder { role: RoleId, user: UserId },
    /// Choose a member to give the role in the editor to.
    AddRoleHolder,
    /// Show all members of the party, or the ones online or offline.
    SetMemberFilter(MemberFilter),
    /// Narrow the Members page to the next role, and after the last one
    /// back to any role.
    CycleMemberRoleFilter,
    /// Open the menu of a member of the Members page, or close it.
    ToggleMemberMenu(UserId),
    /// Close the menu of the Members page.
    CloseMemberMenu,
    /// Choose the roles of a member.
    ChangeMemberRoles(UserId),
    /// Change the name a member goes by in the party.
    ChangeMemberNickname(UserId),
    /// Mute a member for everyone, or lift that.
    SetServerMute(UserId, bool),
    /// Take a member of the party to another voice room.
    MoveMember { user: UserId, room: RoomId },
    /// Ask before a member is removed from the party. They may join again.
    KickMember(UserId),
    /// Ask before a member is removed and their key kept out.
    BanMember(UserId),
    /// Load the members the Members page does not list yet.
    LoadMoreMembers,
    /// Choose which join codes the Join codes page lists.
    SetCodeFilter(CodeFilter),
    /// Open the panel of a new join code, which asks its role, its lifetime
    /// and its note before it is made.
    CreateJoinCode,
    /// Make the join code the panel asked about.
    MakeJoinCode,
    /// Make an unused join code useless.
    RevokeJoinCode(u32),
    /// Copy the join code that was just created.
    CopyNewJoinCode,
    /// Copy the code that was just created in its other spelling, the
    /// `parties://` link: from the dialog of its QR code.
    CopyJoinLink,
    /// Show the code that was just created as a QR code.
    ShowJoinQr,
    /// Close the panel of the code that was just created. Its full text
    /// is gone after that.
    CloseNewJoinCode,
    /// Choose which entries the audit log lists.
    SetAuditFilter(AuditFilter),
    /// Load the entries before the oldest one listed.
    LoadOlderAudit,
    /// Lift a ban, by its id.
    Unban(u32),
    /// Put a channel into the editor of the Channels page.
    SelectAdminChannel(AdminChannel),
    /// Take the name and topic fields as the channel's.
    CommitChannel,
    /// Show the overrides of a role in the channel in the editor.
    SelectOverrideRole(RoleId),
    /// Allow or deny a permission for a role in a channel, or leave it to
    /// the role.
    SetOverride {
        channel: AdminChannel,
        role: RoleId,
        permission: Permissions,
        to: OverrideState,
    },
    /// Choose another role to override in the channel in the editor.
    AddOverrideRole,
    /// Choose the member whose permission the Channels page explains.
    PickEffectiveMember,
}
