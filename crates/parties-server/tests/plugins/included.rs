//! Plugins that come with the server: what the owner is offered, and that one
//! they add is a plugin like one whose file was sent.

use parties_perm::Permissions;
use parties_plugin_api::manifest::PluginId;
use parties_proto::limits::MAX_PLUGINS;
use parties_proto::plugins::PluginListing;
use parties_proto::v2::{self, PluginConflict, PluginState, StatusCode, client_frame::Body};
use parties_server::audit::AuditAction;
use parties_testkit::TestPlugin;

use super::common::plugins::{announce, facts};
use super::common::{Client, Harness, OWNER_SEED, code};
use super::rights::member;
use super::{
    MUSIC, approve, asked, channels, enable, kept, last_entry, listed, music, remove, restarted,
    set, state, text, unapproved,
};

/// The versions that are offered, each with whether the party has another
/// package of the plugin, which it replaces.
fn offered(h: &mut Harness, by: Client) -> Vec<(String, bool)> {
    let listing = h.plugin_listing(by);
    let included = listing.included.into_iter();
    included
        .map(|one| (one.version, one.replaces_installed))
        .collect()
}

fn new(version: &str) -> Vec<(String, bool)> {
    vec![(version.to_owned(), false)]
}

fn update(version: &str) -> Vec<(String, bool)> {
    vec![(version.to_owned(), true)]
}

fn refused(h: &mut Harness, by: Client, body: Body) -> PluginConflict {
    h.refused_whole(by, body, StatusCode::Conflict)
        .plugin_conflict()
}

/// What may be added says of itself what the list says of a plugin that is
/// there, and nothing is done with it before the owner asks.
#[test]
fn what_comes_with_the_server_is_offered_and_not_installed() {
    let (mut h, owner) = Harness::open();
    let friend = h.join(2, "Friend");
    let before = (h.durable().clone(), h.audit_len());
    h.comes_with(&[music("1.0.0")]);
    let PluginListing {
        plugins, included, ..
    } = h.plugin_listing(owner);
    assert!(plugins.is_empty());
    assert_eq!((h.durable(), h.audit_len()), (&before.0, before.1));
    let list = Body::ListPlugins(v2::ListPlugins::default());
    assert_eq!(code(&h.bulk(friend, list)), StatusCode::PermissionDenied);

    let package = music("1.0.0").pack();
    let [one] = &included[..] else {
        panic!("one is offered: {included:?}");
    };
    assert_eq!((&one.id[..], &one.version[..]), (MUSIC, "1.0.0"));
    assert_eq!(one.name, "A plugin of the tests");
    assert_eq!(one.summary, "It does nothing");
    assert_eq!(one.publisher, "The tests");
    assert_eq!(one.size, package.len() as u64);
    assert_eq!(one.sha512[..], facts(&package).sha512);
    assert!(!one.replaces_installed);

    h.ok(owner, h.add_included(&music("1.0.0")));
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsApproval, "and it is off");
    assert!(!info.enabled);
    assert_eq!(info.abilities, one.abilities, "the same rows");
    assert!(asked(&info).eq(["voice-play"]));
    h.check();
}

/// Of one plugin the newest that is not installed is there to be added, and
/// never one that is older than what the party has.
#[test]
fn only_what_can_be_added_is_offered() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.1.0"));
    for (folder, expected) in [
        (music("1.1.0"), vec![]),
        (music("1.0.9"), vec![]),
        (music("1.1.0-rc.1"), vec![]),
        (music("1.10.0"), update("1.10.0")),
        // The same version with other bytes.
        (music("1.1.0").asking("chat-post = true"), update("1.1.0")),
    ] {
        h.comes_with(std::slice::from_ref(&folder));
        assert_eq!(offered(&mut h, owner), expected, "{folder:?}");
        if expected.is_empty() {
            h.refused_whole(owner, h.add_included(&folder), StatusCode::NotFound);
        }
    }
    h.comes_with(&[music("2.0.0")]);
    h.ok(owner, h.add_included(&music("2.0.0")));
    assert!(offered(&mut h, owner).is_empty(), "now it is there");
    h.ok(owner, remove(false));
    h.plugin_files_gone();
    assert_eq!(offered(&mut h, owner), new("2.0.0"), "once more");
    h.check();
}

/// It takes the way of a package that was sent, with all that is kept.
#[test]
fn an_update_from_the_server_is_an_update() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    h.comes_with(&[music("1.0.0")]);
    let first = h.add_included(&music("1.0.0"));
    let taken = h.request_with_reason(owner, first, "we want music");
    assert_eq!(code(&taken), StatusCode::Ok);
    let entry = last_entry(&h);
    assert_eq!(entry.action, AuditAction::PluginInstalled);
    assert_eq!(
        (entry.actor, &entry.reason[..]),
        (Some(owner.user), "we want music")
    );
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    h.ok(owner, set(&[("greeting", text("hello"))]));
    h.ok(owner, channels(&[general]));
    h.ok(owner, enable(false));

    let (mut h, owner) = restarted(h);
    let third = music("1.1.0").asking("voice-play = true\nchat-post = true");
    h.comes_with(std::slice::from_ref(&third));
    let (installed, number) = (kept(&h).clone(), kept(&h).number);
    let listing = h.plugin_listing(owner);
    assert_eq!(kept(&h), &installed, "an update is not taken by itself");
    let abilities = listing.included[0].abilities.iter();
    let asks: Vec<_> = abilities
        .map(|one| (&one.capability[..], one.approved))
        .collect();
    assert_eq!(asks, [("voice-play", true), ("chat-post", false)]);

    h.ok(owner, h.add_included(&third));
    let after = kept(&h);
    assert_eq!((after.number, &after.version[..]), (number, "1.1.0"));
    assert_eq!(after.settings, installed.settings);
    assert_eq!(after.channels, installed.channels);
    assert_eq!(last_entry(&h).action, AuditAction::PluginInstalled);
    assert_eq!(unapproved(&listed(&mut h, owner)), ["chat-post"]);
    h.check();
}

#[test]
fn a_request_is_for_the_package_that_was_listed_and_for_what_the_party_has() {
    let (mut h, owner) = Harness::open();
    h.comes_with(&[music("1.0.0")]);
    let of_the_first = h.add_included(&music("1.0.0"));
    let of_another = h.add_included(&music("1.1.0"));
    assert_eq!(
        refused(&mut h, owner, of_another),
        PluginConflict::PackageChanged
    );
    h.install(owner, &music("0.9.0"));
    assert_eq!(
        refused(&mut h, owner, of_the_first),
        PluginConflict::PartyChanged
    );
    let other = TestPlugin::new("org.example.other", "1.0.0");
    h.refused_whole(owner, h.add_included(&other), StatusCode::NotFound);
    h.ok(owner, h.add_included(&music("1.0.0")));

    h.ok(owner, remove(false));
    let too_early = h.request(owner, h.add_included(&music("1.0.0")));
    let status = too_early.status.expect("a refusal");
    assert_eq!(status.code(), StatusCode::Conflict);
    assert_eq!(status.plugin_conflict(), PluginConflict::StillRemoving);
    h.check();
}

#[test]
fn one_package_is_on_its_way_whether_it_is_sent_or_comes_with_the_server() {
    let (mut h, owner) = Harness::open();
    h.comes_with(&[music("1.0.0")]);
    let add = h.add_included(&music("1.0.0"));
    let request = h.command(owner, add.clone());
    for body in [add, announce(&music("1.1.0").pack())] {
        assert_eq!(
            refused(&mut h, owner, body),
            PluginConflict::AnotherOnItsWay
        );
    }
    h.refused_whole(owner, remove(false), StatusCode::NotFound);
    assert!(h.plugins.answers.is_empty(), "nobody is answered early");
    h.included_arrives();
    let answer = h.plugins.answers.pop().expect("an answer");
    assert_eq!(answer.session, owner.session);
    assert_eq!(answer.response.request_id, request);
    assert_eq!(answer.response.status, None);
    assert!(h.plugins.answers.is_empty(), "and once");
    // The way is free again.
    h.install(owner, &music("1.1.0"));
    h.check();
}

/// The file is read again when it is to be added. Whoever asked hears that it
/// is not what it was, and it is offered to nobody any more.
#[test]
fn a_file_that_is_another_by_now_is_not_offered_any_more() {
    let (mut h, owner) = Harness::open();
    h.comes_with(&[music("1.0.0")]);
    let changed = v2::Status {
        code: StatusCode::Conflict.into(),
        plugin_conflict: PluginConflict::PackageChanged.into(),
        ..v2::Status::default()
    };
    let broken = v2::Status {
        code: StatusCode::Internal.into(),
        ..v2::Status::default()
    };
    for (status, stays) in [(broken, true), (changed, false)] {
        h.command(owner, h.add_included(&music("1.0.0")));
        let asked = h.plugins.to_install.take().expect("it is to be added");
        drop(asked.ticket);
        let who = (asked.session, asked.request_id);
        h.included_ends(who, &asked.plugin, Err(status.clone()));
        let answer = h.plugins.answers.pop().expect("an answer");
        assert_eq!(answer.response.status, Some(status));
        assert_eq!(!offered(&mut h, owner).is_empty(), stays);
    }
    h.refused_whole(owner, h.add_included(&music("1.0.0")), StatusCode::NotFound);
    h.check();
}

#[test]
fn the_rules_of_an_installation_hold_for_it() {
    let (mut h, owner) = Harness::open();
    let friend = h.join(2, "Friend");
    h.comes_with(&[music("1.0.0")]);
    let add = h.add_included(&music("1.0.0"));
    h.refused_whole(friend, add.clone(), StatusCode::PermissionDenied);
    // Who manages the server may see the list, and is refused before anything of
    // the request is looked at or read.
    let manager = member(&mut h, owner, 3, Permissions::MANAGE_SERVER);
    assert_eq!(offered(&mut h, manager), new("1.0.0"));
    let another = h.add_included(&music("1.1.0"));
    h.refused_whole(manager, another, StatusCode::PermissionDenied);

    // Whoever asked is not the owner any more when the file was read.
    h.command(owner, add);
    let (_, outcome) = h.world.reset_owner("lost the key", h.now);
    h.absorb(outcome);
    h.included_arrives();
    let answer = h.plugins.answers.pop().expect("an answer");
    assert_eq!(code(&answer.response), StatusCode::PermissionDenied);
    assert!(h.durable().plugins.is_empty());

    let (mut h, owner) = Harness::open();
    for number in 0..MAX_PLUGINS {
        let plugin = TestPlugin::new(&format!("org.example.number{number}"), "1.0.0");
        h.install(owner, &plugin);
    }
    h.comes_with(&[music("1.0.0")]);
    let full = h.request(owner, h.add_included(&music("1.0.0")));
    assert_eq!(code(&full), StatusCode::LimitExceeded);
    assert_eq!(h.durable().plugins.len(), MAX_PLUGINS);
}

/// Whoever asked has left meanwhile: it is installed, and nobody is written to.
#[test]
fn nobody_is_answered_whose_connection_is_gone() {
    let (mut h, owner) = Harness::open();
    h.comes_with(&[music("1.0.0")]);
    h.command(owner, h.add_included(&music("1.0.0")));
    h.disconnect(owner);
    h.included_arrives();
    assert!(h.plugins.answers.is_empty());
    let owner = h.join(OWNER_SEED, "Owner");
    assert_eq!(state(&mut h, owner), PluginState::NeedsApproval);
}

/// The server listens before it has read its folder.
#[test]
fn until_the_folder_is_read_nothing_of_it_is_offered() {
    let (mut h, owner) = Harness::open();
    assert!(!h.plugin_listing(owner).is_reading_included);
    h.world.read_included_plugins();
    let listing = h.plugin_listing(owner);
    assert!(listing.is_reading_included, "more may come");
    assert!(listing.included.is_empty());
    let add = h.add_included(&music("1.0.0"));
    h.refused_whole(owner, add.clone(), StatusCode::FailedPrecondition);
    h.comes_with(&[music("1.0.0")]);
    assert!(!h.plugin_listing(owner).is_reading_included);
    assert_eq!(offered(&mut h, owner), new("1.0.0"));
    h.ok(owner, add);
}

/// Nobody else could bring the package back that the server lost or cannot
/// read.
#[test]
fn a_package_the_server_has_no_more_is_offered_again_although_it_is_installed() {
    for lost in [PluginState::InstallAgain, PluginState::Unreadable] {
        let (mut h, owner) = Harness::open();
        h.comes_with(&[music("1.0.0")]);
        h.ok(owner, h.add_included(&music("1.0.0")));
        assert!(offered(&mut h, owner).is_empty());
        if lost == PluginState::Unreadable {
            let id = PluginId::parse(MUSIC).expect("an id");
            h.plugins.unreadable.insert(id);
        } else {
            h.plugins.packages.clear();
        }
        let mut h = h.restart();
        let owner = h.join(OWNER_SEED, "Owner");
        assert_eq!(state(&mut h, owner), lost);
        assert_eq!(offered(&mut h, owner), update("1.0.0"));
        h.ok(owner, h.add_included(&music("1.0.0")));
        assert_eq!(state(&mut h, owner), PluginState::NeedsApproval);
        assert!(offered(&mut h, owner).is_empty());
        h.check();
    }
}
