//! What a channel allows or denies a role, as it is sent.

use super::*;

/// A press for Moderator in the Lobby.
fn sets(permission: Permissions, to: OverrideState) -> AdminCommand {
    AdminCommand::SetOverride {
        channel: AdminChannel::Voice(RoomId(LOBBY)),
        role: RoleId(101),
        permission,
        to,
    }
}

#[test]
fn an_override_is_sent_as_it_is_set_and_deleted_when_nothing_is_left() {
    let mut sources = with_roles();
    let mut view = on_party();
    view.admin.channel = Some(AdminChannel::Voice(RoomId(LOBBY)));

    // A role is added to the overrides of the channel through the dialog
    // that picks one, and shown.
    admin(&mut view, &sources, AdminCommand::AddOverrideRole);
    assert!(go(&mut view, &sources, Command::Pick(101)).is_empty());
    assert_eq!(view.admin.override_target, Some(RoleId(101)));
    admin(
        &mut view,
        &sources,
        AdminCommand::SelectOverrideRole(RoleId(EVERYONE)),
    );
    assert_eq!(view.admin.override_target, Some(RoleId(EVERYONE)));
    // A role that has no overrides there cannot be shown.
    admin(
        &mut view,
        &sources,
        AdminCommand::SelectOverrideRole(RoleId(102)),
    );
    assert_eq!(view.admin.override_target, Some(RoleId(EVERYONE)));
    admin(
        &mut view,
        &sources,
        AdminCommand::SelectOverrideRole(RoleId(101)),
    );

    let effects = admin(
        &mut view,
        &sources,
        sets(Permissions::SPEAK, OverrideState::Deny),
    );
    assert_eq!(
        request(&effects).request,
        PartyRequest::SetOverwrite(v2::SetOverwrite {
            channel_id: LOBBY,
            base_revision: 1,
            overwrite: Some(v2::Overwrite {
                target: Some(Target::RoleId(101)),
                allow: 0,
                deny: Permissions::SPEAK.bits(),
            }),
        })
    );
    // Leaving something to the role that already is left to it sends
    // nothing.
    assert!(
        admin(
            &mut view,
            &sources,
            sets(Permissions::CONNECT, OverrideState::Inherit)
        )
        .is_empty()
    );

    // The party has the override now; taking its last bit away deletes it.
    let mut lobby = channel(LOBBY, ChannelKind::Voice, "Lobby");
    lobby.revision = 2;
    lobby.overwrites = vec![v2::Overwrite {
        target: Some(Target::RoleId(101)),
        allow: 0,
        deny: Permissions::SPEAK.bits(),
    }];
    data(&mut sources).channels = table(vec![lobby], |channel| channel.id);
    let effects = admin(
        &mut view,
        &sources,
        sets(Permissions::SPEAK, OverrideState::Inherit),
    );
    assert_eq!(
        request(&effects).request,
        PartyRequest::DeleteOverwrite(v2::DeleteOverwrite {
            channel_id: LOBBY,
            base_revision: 2,
            target: Some(delete_overwrite::Target::RoleId(101)),
        })
    );
    // The role stays in the list with nothing overridden.
    assert!(view.admin.extra_overrides.contains(&RoleId(101)));
}
