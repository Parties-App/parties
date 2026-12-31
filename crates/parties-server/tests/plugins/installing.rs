//! A package from its announcement on: one at a time, for a while, and what
//! an update keeps.

use parties_proto::limits::{MAX_PLUGINS, PLUGIN_UPLOAD_WAIT};
use parties_proto::v2::{
    ChannelKind, PluginState, StatusCode, client_frame::Body, response::Payload,
};
use parties_server::outcome::Outcome;
use parties_server::plugins::SettingValue;
use parties_testkit::TestPlugin;

use super::common::plugins::{announce, facts};
use super::common::{Client, Harness};
use super::{
    MUSIC, approve, asked, channels, enable, kept, last_entry, listed, music, remove, secret, set,
    state, text, unapproved,
};

fn token(h: &mut Harness, by: Client, package: &[u8]) -> [u8; 16] {
    match h.ok(by, announce(package)) {
        Some(Payload::InstallPlugin(accepted)) => {
            accepted.upload_token[..].try_into().expect("a token")
        }
        other => panic!("InstallPlugin answers with a token, not {other:?}"),
    }
}

#[test]
fn an_approval_is_for_the_package_the_owner_was_shown() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    // The same version asking for the same, and another file.
    let another = facts(&music("1.0.0").with_settings("").pack()).sha512;
    let mut other_file = approve(&h, "1.0.0", &["voice-play"]);
    if let Body::ApprovePlugin(approval) = &mut other_file {
        approval.sha512 = another.to_vec().into();
    }
    for body in [
        other_file,
        approve(&h, "0.9.0", &["voice-play"]),
        approve(&h, "1.0.0", &[]),
        approve(&h, "1.0.0", &["voice-play", "chat-read"]),
        approve(&h, "1.0.0", &["chat-read"]),
    ] {
        h.refused_whole(owner, body, StatusCode::Conflict);
    }
    assert_eq!(state(&mut h, owner), PluginState::NeedsApproval);
    // Also when nothing is left to approve: the owner was shown another file.
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    h.refused_whole(
        owner,
        approve(&h, "0.9.0", &["voice-play"]),
        StatusCode::Conflict,
    );
}

#[test]
fn an_update_keeps_what_the_new_version_still_has() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    h.install(owner, &music("1.0.0"));
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    let values = [
        ("greeting", text("hello")),
        ("token", secret("hush")),
        ("volume", text("9")),
        ("look", text("light")),
    ];
    h.ok(owner, set(&values));
    h.ok(owner, channels(&[general]));
    h.ok(owner, enable(true));
    assert_eq!(state(&mut h, owner), PluginState::Preparing);
    let number = kept(&h).number;

    // The greeting is gone, the volume goes to 8 only, and the look is a
    // text now.
    let settings = r#"
[[setting]]
key = "token"
kind = "secret"
label = "label"
required = true
[[setting]]
key = "volume"
kind = "number"
label = "label"
least = 0
most = 8
[[setting]]
key = "look"
kind = "text"
label = "label"
"#;
    let second = TestPlugin::new(MUSIC, "2.0.0")
        .asking("voice-play = true")
        .with_settings(settings);
    h.install(owner, &second);
    let plugin = kept(&h);
    assert_eq!((plugin.number, &plugin.version[..]), (number, "2.0.0"));
    assert!(plugin.channels.iter().eq([&general]));
    let left: Vec<_> = plugin.settings.iter().collect();
    let look = SettingValue::Plain("light".to_owned());
    let token = SettingValue::Secret;
    assert_eq!(
        left,
        [(&"look".to_owned(), &look), (&"token".to_owned(), &token)]
    );
    assert_eq!(state(&mut h, owner), PluginState::Preparing, "it goes on");
    let entry = last_entry(&h);
    let version = &entry.changes[0];
    assert_eq!(
        (&version.before[..], &version.after[..]),
        ("1.0.0", "2.0.0")
    );
    // What did not fit the new version is said to be gone.
    let gone = entry.changes[2..].iter();
    let gone: Vec<_> = gone
        .map(|change| (&change.field[..], &change.before[..], &change.after[..]))
        .collect();
    assert_eq!(
        gone,
        [
            ("setting.greeting", "hello", ""),
            ("setting.volume", "9", "")
        ]
    );

    // It asks for more: it does not run until that is approved.
    let third = music("3.0.0").asking("voice-play = true\nchat-post = true");
    h.install(owner, &third);
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsApproval);
    assert_eq!(unapproved(&info), ["chat-post"]);
    h.ok(owner, approve(&h, "3.0.0", &["voice-play", "chat-post"]));
    assert_eq!(state(&mut h, owner), PluginState::Preparing);

    // What it did not ask for in between is asked again.
    h.install(owner, &music("4.0.0"));
    h.install(owner, &third);
    assert_eq!(unapproved(&listed(&mut h, owner)), ["chat-post"]);
    h.check();
}

#[test]
fn an_update_that_begins_to_hear_or_read_works_in_no_channel_until_the_owner_says_so() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    h.install(owner, &music("1.0.0"));
    h.ok(owner, channels(&[general]));
    let reads = music("2.0.0").asking("chat-read = true");
    h.install(owner, &reads);
    assert!(kept(&h).channels.is_empty());
    let entry = last_entry(&h);
    let gone = entry
        .changes
        .iter()
        .find(|change| change.field == "channels_removed");
    assert_eq!(gone.expect("logged").before, general.0.to_string());
    h.ok(owner, channels(&[general]));
    h.install(owner, &music("3.0.0").asking("chat-read = true"));
    assert!(!kept(&h).channels.is_empty(), "it read there before");
    h.check();
}

#[test]
fn one_package_is_taken_at_a_time_and_its_token_is_good_once_and_for_a_while() {
    let (mut h, owner) = Harness::open();
    let friend = h.join(2, "Friend");
    let package = music("1.0.0").pack();

    // The second announcement takes the place of one nobody followed.
    let first = token(&mut h, owner, &package);
    let second = token(&mut h, owner, &package);
    assert!(
        h.world
            .plugin_ticket(owner.session, &first, h.now)
            .is_none()
    );
    assert!(
        h.world
            .plugin_ticket(friend.session, &second, h.now)
            .is_none()
    );
    let ticket = h.world.plugin_ticket(owner.session, &second, h.now);
    let ticket = ticket.expect("the token is good");
    assert!(
        h.world
            .plugin_ticket(owner.session, &second, h.now)
            .is_none(),
        "for one stream"
    );
    h.refused_whole(owner, announce(&package), StatusCode::Conflict);
    drop(ticket);

    let late = token(&mut h, owner, &package);
    h.advance(u64::try_from(PLUGIN_UPLOAD_WAIT.as_millis()).expect("short") + 1);
    assert!(h.world.plugin_ticket(owner.session, &late, h.now).is_none());
    assert!(h.durable().plugins.is_empty());
}

#[test]
fn who_is_no_longer_the_owner_installs_nothing_that_was_under_way() {
    let (mut h, owner) = Harness::open();
    let package = music("1.0.0").pack();
    let token = token(&mut h, owner, &package);
    let ticket = h.world.plugin_ticket(owner.session, &token, h.now);
    let ticket = ticket.expect("the token is good");
    h.world
        .plugin_checked(&ticket, facts(&package))
        .expect("still the owner");
    let (_, outcome) = h.world.reset_owner("lost the key", h.now);
    h.absorb(outcome);
    let entries = h.world.storage().audit_len().expect("the log");
    let (installed, outcome): (_, Outcome) = h.world.plugin_placed(&ticket, h.now);
    h.absorb(outcome);
    let status = installed.expect_err("nobody is the owner");
    assert_eq!(status.code(), StatusCode::PermissionDenied);
    assert!(h.durable().plugins.is_empty());
    assert_eq!(h.world.storage().audit_len().expect("the log"), entries);
    let kept = h.world.storage().load().expect("the database loads");
    assert_eq!(kept.as_ref(), Some(h.durable()));
}

#[test]
fn an_id_is_free_again_once_the_files_of_what_was_removed_are_gone() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    h.ok(owner, remove(false));
    let status = h.install_with(owner, &music("1.0.0"), "").unwrap_err();
    assert_eq!(status.code(), StatusCode::Conflict);
    h.check();
    h.plugin_files_gone();
    h.install(owner, &music("1.0.0"));
    assert!(kept(&h).settings.is_empty());
    h.check();
}

#[test]
fn a_plugin_is_not_removed_while_its_new_package_is_put_in_place() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    let package = music("2.0.0").pack();
    let token = token(&mut h, owner, &package);
    let ticket = h.world.plugin_ticket(owner.session, &token, h.now);
    let ticket = ticket.expect("the token is good");
    h.world
        .plugin_checked(&ticket, facts(&package))
        .expect("it may be installed");
    h.refused_whole(owner, remove(false), StatusCode::Conflict);
    drop(ticket);
    h.ok(owner, remove(false));
}

#[test]
fn a_server_takes_so_many_plugins_and_still_updates_them() {
    let (mut h, owner) = Harness::open();
    let plugin = |number: usize| TestPlugin::new(&format!("org.example.p{number}"), "1.0.0");
    for number in 0..MAX_PLUGINS {
        h.install(owner, &plugin(number));
    }
    let status = h.install_with(owner, &plugin(MAX_PLUGINS), "").unwrap_err();
    assert_eq!(status.code(), StatusCode::LimitExceeded);
    h.install(owner, &plugin(0));
    assert_eq!(h.plugin_list(owner).len(), MAX_PLUGINS);
    h.check();
}

#[test]
fn an_announcement_that_breaks_a_bound_is_refused() {
    let (mut h, owner) = Harness::open();
    let good = announce(&music("1.0.0").pack());
    let Body::InstallPlugin(good) = good else {
        unreachable!()
    };
    for size in [0, 64 * 1024 * 1024 + 1, u64::MAX] {
        let body = Body::InstallPlugin(parties_proto::v2::InstallPlugin {
            size,
            ..good.clone()
        });
        h.refused_whole(owner, body, StatusCode::Invalid);
    }
    let body = Body::InstallPlugin(parties_proto::v2::InstallPlugin {
        sha512: vec![1; 32].into(),
        ..good
    });
    h.refused_whole(owner, body, StatusCode::Invalid);
}

/// The log says all that was asked for and in which channels, however much
/// that is.
#[test]
fn nothing_is_left_out_of_the_log_in_silence() {
    let (mut h, owner) = Harness::open();
    let places: Vec<String> = (0..32)
        .map(|n| {
            format!(
                "tcp://a-host-with-a-long-name-of-its-own-{n}.of-a-large-network.example:{n}{n}"
            )
        })
        .map(|place| place.replace(":00", ":1"))
        .collect();
    let plugin = music("1.0.0").asking(&format!("voice-play = true\nnetwork = {places:?}"));
    h.install(owner, &plugin);
    let asked: Vec<String> = asked(&listed(&mut h, owner)).map(str::to_owned).collect();
    assert_eq!(asked.len(), 33);
    let logged = |h: &Harness, field: &str, removed: bool| -> Vec<String> {
        let entry = last_entry(h);
        let changes = entry.changes.iter().filter(|change| change.field == field);
        changes
            .flat_map(|change| {
                let (value, other) = match removed {
                    true => (&change.before, &change.after),
                    false => (&change.after, &change.before),
                };
                assert_eq!(other, "");
                value.split(", ").map(str::to_owned).collect::<Vec<_>>()
            })
            .collect()
    };
    assert_eq!(logged(&h, "asks_for", false), asked);
    let capabilities: Vec<&str> = asked.iter().map(String::as_str).collect();
    h.ok(owner, approve(&h, "1.0.0", &capabilities));
    assert_eq!(logged(&h, "approved", false), asked);

    let made: Vec<_> = (0..20)
        .map(|n| h.create_channel(owner, ChannelKind::Text, &format!("room-{n}"), None))
        .collect();
    let ids: Vec<String> = made.iter().map(|channel| channel.0.to_string()).collect();
    h.ok(owner, channels(&made));
    assert_eq!(logged(&h, "channels_added", false), ids);
    h.ok(owner, channels(&made[..1]));
    assert_eq!(logged(&h, "channels_removed", true), ids[1..]);
    assert!(logged(&h, "channels_added", false).is_empty());
    h.check();
}
