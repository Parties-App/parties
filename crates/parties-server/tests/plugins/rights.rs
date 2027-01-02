//! Who may do what with a plugin, and what a member is not told.

use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind, StatusCode, client_frame::Body};
use parties_testkit::TestPlugin;

use super::common::plugins::announce;
use super::common::{Client, Harness};
use super::{
    MUSIC, approve, channels, enable, kept, last_entry, listed, log, music, remove, set, text,
};

/// Every request about plugins, with whether only the owner makes it.
fn requests(h: &Harness) -> [(Body, bool); 8] {
    [
        (announce(&music("2.0.0").pack()), true),
        (approve(h, "1.0.0", &["voice-play"]), true),
        (remove(false), true),
        (log(), true),
        (set(&[("greeting", text("hello"))]), false),
        (channels(&[h.channel("general")]), false),
        (enable(true), false),
        (Body::ListPlugins(v2::ListPlugins::default()), false),
    ]
}

/// A member with a role that holds these permissions.
pub fn member(h: &mut Harness, owner: Client, seed: u8, held: Permissions) -> Client {
    let member = h.join(seed, &format!("Member {seed}"));
    let role = h.create_role(owner, &format!("Role {seed}"), held);
    h.assign(owner, member, role);
    member
}

#[test]
fn every_request_is_refused_to_every_kind_of_member_who_may_not_make_it() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    let all_but_the_server =
        Permissions::ALL - Permissions::MANAGE_SERVER - Permissions::ADMINISTRATOR;
    let nobody = h.join(2, "Nobody");
    let moderator = member(&mut h, owner, 3, all_but_the_server);
    let manager = member(&mut h, owner, 4, Permissions::MANAGE_SERVER);
    let administrator = member(&mut h, owner, 5, Permissions::ADMINISTRATOR);
    for (body, owner_alone) in requests(&h) {
        for stranger in [nobody, moderator] {
            let status = refused(&mut h, stranger, body.clone());
            assert_eq!(
                status.missing_permissions,
                Permissions::MANAGE_SERVER.bits()
            );
        }
        for trusted in [manager, administrator] {
            if owner_alone {
                let status = refused(&mut h, trusted, body.clone());
                assert!(status.message.contains("only the owner"));
            }
        }
    }
    for (body, owner_alone) in requests(&h) {
        if !owner_alone {
            for trusted in [manager, administrator] {
                match body {
                    Body::ListPlugins(_) => drop(h.plugin_list(trusted)),
                    _ => drop(h.ok(trusted, body.clone())),
                }
            }
        }
    }
    h.check();
}

fn refused(h: &mut Harness, by: Client, body: Body) -> v2::Status {
    if matches!(body, Body::ListPlugins(_)) {
        let response = h.bulk(by, body);
        assert!(response.payload.is_none());
        let status = response.status.expect("a refusal");
        assert_eq!(status.code(), StatusCode::PermissionDenied);
        return status;
    }
    h.refused_whole(by, body, StatusCode::PermissionDenied)
}

#[test]
fn a_channel_somebody_does_not_see_is_not_named_to_them_and_stays() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    let manager = member(&mut h, owner, 2, Permissions::MANAGE_SERVER);
    let general = h.channel("general");
    let hidden = h.create_channel(owner, ChannelKind::Text, "board", None);
    let everyone = h.everyone();
    h.overwrite_role(
        owner,
        hidden,
        everyone,
        Permissions::EMPTY,
        Permissions::VIEW_CHANNEL,
    );
    h.ok(owner, channels(&[general, hidden]));
    let seen = |info: v2::PluginInfo| (info.channel_ids, info.works_elsewhere);
    // That there are more is said, and not which.
    assert_eq!(seen(listed(&mut h, manager)), (vec![general.0], true));
    let all = vec![general.0, hidden.0];
    assert_eq!(seen(listed(&mut h, owner)), (all, false));

    // Naming it is answered as naming one that was never there.
    let there = h.refused_whole(manager, channels(&[general, hidden]), StatusCode::NotFound);
    let nowhere = channels(&[general, parties_perm::ChannelId(4242)]);
    let nowhere = h.refused_whole(manager, nowhere, StatusCode::NotFound);
    assert_eq!(there, nowhere);

    // What the manager says is of the channels the manager sees.
    h.ok(manager, channels(&[]));
    assert!(kept(&h).channels.iter().eq([&hidden]));
    let entry = last_entry(&h);
    assert_eq!(entry.changes.len(), 1);
    assert_eq!(entry.changes[0].before, general.0.to_string());

    // A channel that goes, goes from the plugin.
    h.ok(
        owner,
        Body::DeleteChannel(v2::DeleteChannel {
            channel_id: hidden.0,
        }),
    );
    assert!(kept(&h).channels.is_empty());
    let category = h.create_channel(owner, ChannelKind::Category, "all", None);
    h.refused_whole(owner, channels(&[category]), StatusCode::Invalid);
    h.check();
}

#[test]
fn only_the_owner_says_where_a_plugin_hears_or_reads() {
    for asks in ["voice-listen = true", "chat-read = true"] {
        let (mut h, owner) = Harness::open();
        let listener = TestPlugin::new(MUSIC, "1.0.0").asking(asks);
        h.install(owner, &listener);
        let administrator = member(&mut h, owner, 2, Permissions::ADMINISTRATOR);
        let (general, voice) = (h.channel("general"), h.channel("General"));
        h.refused_whole(
            administrator,
            channels(&[general]),
            StatusCode::PermissionDenied,
        );
        h.ok(owner, channels(&[general, voice]));
        // Fewer channels is less for it to hear.
        h.ok(administrator, channels(&[general]));
        assert!(kept(&h).channels.iter().eq([&general]));
        h.refused_whole(
            administrator,
            channels(&[general, voice]),
            StatusCode::PermissionDenied,
        );
        h.check();
    }
}

#[test]
fn a_server_without_plugins_takes_no_request_about_them_and_forgets_none() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    h.ok(owner, enable(true));
    let before = h.durable().clone();
    h.plugins.offered = false;
    let mut h = h.restart();
    let owner = h.join(owner.seed, "Owner");
    for (body, _) in requests(&h) {
        if matches!(body, Body::ListPlugins(_)) {
            h.bulk_refused(owner, body, StatusCode::Unsupported);
        } else {
            h.refused_whole(owner, body, StatusCode::Unsupported);
        }
    }
    assert_eq!(h.durable(), &before);
    h.plugins.offered = true;
    let mut h = h.restart();
    let owner = h.join(owner.seed, "Owner");
    assert!(listed(&mut h, owner).enabled);
}
