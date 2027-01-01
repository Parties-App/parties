//! Whoever manages channels may make one that their roles do not let them see,
//! and may hide one from themself: the request is done, and its answer has no
//! channel. One they do not see is none that they can change
//! (`docs/architecture/05-permissions-and-roles.md` section 7.3).

mod support;

use parties_core::{Connect, RequestError, ServerRef, SessionHandle};
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind, delete_overwrite, overwrite::Target};
use support::real::{RealServer, secret};
use support::{Client, soon};

async fn session(client: &Client, reference: ServerRef) -> SessionHandle {
    let connected = soon(client.engine.connect(reference)).await;
    let Connect::Connected(session) = connected.expect("the server admits it") else {
        panic!("a link vouches for the key");
    };
    client.engine.session(session).expect("the session")
}

fn room(name: &str) -> v2::CreateChannel {
    v2::CreateChannel {
        kind: ChannelKind::Voice as i32,
        name: name.to_owned(),
        ..v2::CreateChannel::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_that_ends_with_a_channel_not_seen_is_done() {
    let server = RealServer::start(224);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let (first, second) = (Client::new(225), Client::new(226));
    let reference = link.clone().with_display_name("Mila");
    let owner = session(&first, reference.with_join_code(server.owner_code())).await;
    let code = soon(owner.request(v2::CreateJoinCode::default()))
        .await
        .expect("a join code")
        .code;
    let builder = soon(owner.request(v2::CreateRole {
        name: "Builder".to_owned(),
        permissions: (Permissions::MANAGE_CHANNELS | Permissions::MANAGE_ROLES).bits(),
        ..v2::CreateRole::default()
    }))
    .await
    .expect("a role");
    let reference = link.with_display_name("Jonas");
    let jonas = session(&second, reference.with_join_code(secret(&code))).await;
    let everyone = owner.state().everyone_role_id;
    let assign = v2::AssignRole {
        user_id: jonas.state().user_id,
        role_id: builder.id,
    };
    soon(owner.request(assign)).await.expect("the role is his");
    let role = (owner.state().roles.get(everyone))
        .expect("everyone")
        .clone();
    let hide = v2::UpdateRole {
        role_id: everyone,
        base_revision: role.revision,
        permissions: Some(role.permissions & !Permissions::VIEW_CHANNEL.bits()),
        ..v2::UpdateRole::default()
    };
    soon(owner.request(hide)).await.expect("they see nothing");

    assert_eq!(soon(jonas.request(room("Attic"))).await, Ok(None));
    // The owner sees everything.
    let seen = soon(owner.request(room("Cellar"))).await;
    let seen = seen.expect("a room").expect("seen");

    // So with the others that answer with the channel.
    let update = v2::UpdateChannel {
        channel_id: seen.id,
        base_revision: seen.revision,
        topic: Some("Wine".to_owned()),
        ..v2::UpdateChannel::default()
    };
    let changed = soon(owner.request(update)).await.expect("changed");
    let changed = changed.expect("seen");
    assert_eq!(changed.topic, "Wine");
    let overwrite = v2::SetOverwrite {
        channel_id: seen.id,
        base_revision: changed.revision,
        overwrite: Some(v2::Overwrite {
            target: Some(Target::RoleId(everyone)),
            allow: 0,
            deny: Permissions::SPEAK.bits(),
        }),
    };
    let set = soon(owner.request(overwrite)).await.expect("set");
    let set = set.expect("seen");
    assert_eq!(set.overwrites.len(), 1);

    // He cannot change a room he does not see, until everybody sees it.
    let rename = |room: &v2::Channel| v2::UpdateChannel {
        channel_id: room.id,
        base_revision: room.revision,
        name: Some("Vault".to_owned()),
        ..v2::UpdateChannel::default()
    };
    let refused = soon(jonas.request(rename(&set))).await;
    assert!(
        matches!(refused, Err(RequestError::NotFound { .. })),
        "{refused:?}"
    );
    let show = v2::SetOverwrite {
        channel_id: set.id,
        base_revision: set.revision,
        overwrite: Some(v2::Overwrite {
            target: Some(Target::RoleId(everyone)),
            allow: Permissions::VIEW_CHANNEL.bits(),
            deny: 0,
        }),
    };
    let shown = soon(owner.request(show)).await.expect("shown");
    let renamed = soon(jonas.request(rename(&shown.expect("seen")))).await;
    let renamed = renamed.expect("renamed").expect("he sees it");
    // His own change hides it from him.
    let hide = v2::DeleteOverwrite {
        channel_id: renamed.id,
        base_revision: renamed.revision,
        target: Some(delete_overwrite::Target::RoleId(everyone)),
    };
    assert_eq!(soon(jonas.request(hide)).await, Ok(None));
}
