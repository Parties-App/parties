//! Moving roles and channels in their lists: the party gets a whole order.

use super::*;

fn moves(role: u64, up: bool) -> AdminCommand {
    let role = RoleId(role);
    AdminCommand::MoveRole { role, up }
}

#[test]
fn a_role_moves_one_place_and_the_party_gets_the_whole_order() {
    let mut sources = with_roles();
    let party = data(&mut sources);
    let mut roles: Vec<_> = party.roles.values().map(|role| (**role).clone()).collect();
    roles.push(role(103, "Newcomer", 3, Permissions::EMPTY));
    party.roles = table(roles, |role| role.id);
    let mut view = on_party();
    // The list, highest first: Newcomer (3), Moderator (2), Regular (1).

    let effects = admin(&mut view, &sources, moves(101, true));
    let ask = request(&effects);
    assert_eq!(
        ask.request,
        // Every role but `everyone`, lowest first.
        PartyRequest::ReorderRoles(v2::ReorderRoles {
            role_ids: vec![102, 103, 101]
        })
    );
    assert_eq!(ask.failed, "Could not move the role Moderator.");
    let effects = admin(&mut view, &sources, moves(101, false));
    assert_eq!(
        request(&effects).request,
        PartyRequest::ReorderRoles(v2::ReorderRoles {
            role_ids: vec![101, 102, 103]
        })
    );

    // The first role does not go up, the last does not go down, and
    // `everyone` stays where it is.
    assert!(admin(&mut view, &sources, moves(103, true)).is_empty());
    assert!(admin(&mut view, &sources, moves(102, false)).is_empty());
    assert!(admin(&mut view, &sources, moves(EVERYONE, true)).is_empty());
    // Nor does one that is gone.
    assert!(admin(&mut view, &sources, moves(4040, true)).is_empty());
}

#[test]
fn a_channel_moves_among_its_kind_and_the_party_gets_the_order_of_its_parent() {
    let mut sources = one_party();
    let at = |id, kind, name: &str, position| {
        let mut row = channel(id, kind, name);
        row.position = position;
        row
    };
    data(&mut sources).channels = table(
        vec![
            at(LOBBY, ChannelKind::Voice, "Lobby", 0),
            at(GENERAL, ChannelKind::Text, "general", 1),
            at(52, ChannelKind::Voice, "Quiet", 2),
            at(53, ChannelKind::Text, "clips", 3),
            at(54, ChannelKind::Voice, "Late", 4),
        ],
        |channel| channel.id,
    );
    let mut view = on_party();
    let room = |id| AdminChannel::Voice(RoomId(id));

    // Quiet goes above Lobby: the two swap places among all the channels
    // of the top level.
    let effects = go(
        &mut view,
        &sources,
        Command::MoveChannel {
            channel: room(52),
            up: true,
        },
    );
    let ask = request(&effects);
    assert_eq!(
        ask.request,
        PartyRequest::ReorderChannels(v2::ReorderChannels {
            parent_id: 0,
            channel_ids: vec![52, GENERAL, LOBBY, 53, 54]
        })
    );
    assert_eq!(ask.failed, "Could not move the room.");
    let effects = go(
        &mut view,
        &sources,
        Command::MoveChannel {
            channel: AdminChannel::Text(ChannelId(GENERAL)),
            up: false,
        },
    );
    assert_eq!(
        request(&effects).request,
        PartyRequest::ReorderChannels(v2::ReorderChannels {
            parent_id: 0,
            channel_ids: vec![LOBBY, 53, 52, GENERAL, 54]
        })
    );

    // At the end of its list nothing moves, and a channel that is gone
    // does not either.
    for (channel, up) in [
        (room(LOBBY), true),
        (room(54), false),
        (AdminChannel::Text(ChannelId(53)), false),
        (room(4040), true),
    ] {
        assert!(go(&mut view, &sources, Command::MoveChannel { channel, up }).is_empty());
    }

    // The neighbour is in another category: one request cannot swap them.
    let mut sorted = at(54, ChannelKind::Voice, "Late", 4);
    sorted.parent_id = 900;
    let mut rows: Vec<_> = data(&mut sources)
        .channels
        .values()
        .filter(|row| row.id != 54)
        .map(|row| (**row).clone())
        .collect();
    rows.push(sorted);
    data(&mut sources).channels = table(rows, |channel| channel.id);
    assert!(
        go(
            &mut view,
            &sources,
            Command::MoveChannel {
                channel: room(52),
                up: false
            }
        )
        .is_empty()
    );
}
