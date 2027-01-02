//! Plugins in the world: what is kept of one from its installation to its
//! removal, and who decides what
//! (`docs/architecture/21-plugins.md` sections 6 and 8). How the package
//! arrives and lies on the disk is in `net_plugins.rs`.

#[path = "plugins/activities.rs"]
mod activities;
#[path = "plugins/before.rs"]
mod before;
#[path = "plugins/commands.rs"]
mod commands;
mod common;
#[path = "plugins/included.rs"]
mod included;
#[path = "plugins/installing.rs"]
mod installing;
#[path = "plugins/listing.rs"]
mod listing;
#[path = "plugins/lives.rs"]
mod lives;
#[path = "plugins/messages.rs"]
mod messages;
#[path = "plugins/pages.rs"]
mod pages;
#[path = "plugins/places.rs"]
mod places;
#[path = "plugins/questions.rs"]
mod questions;
#[path = "plugins/rights.rs"]
mod rights;
#[path = "plugins/rooms.rs"]
mod rooms;
#[path = "plugins/running.rs"]
mod running;
#[path = "plugins/secrets.rs"]
mod secrets;

use common::plugins::{announce, facts};
use common::{Client, Harness, OWNER_SEED};
use parties_perm::ChannelId;
use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::limits::MAX_PLUGIN_SETTING_LEN;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, PluginSettingFault, PluginState, StatusCode, client_frame::Body};
use parties_server::audit::AuditAction;
use parties_server::plugins::{InstalledPlugin, SettingValue};
use parties_server::world::AskingPlugin;
use parties_testkit::TestPlugin;

const MUSIC: &str = "org.example.music";

/// A setting of each kind; the secret is the one without which the plugin
/// does not run.
const SETTINGS: &str = r#"
[[setting]]
key = "greeting"
kind = "text"
label = "label"
most = 20
[[setting]]
key = "token"
kind = "secret"
label = "label"
most = 40
required = true
[[setting]]
key = "volume"
kind = "number"
label = "label"
least = 0
most = 10
step = 1
default = 5
[[setting]]
key = "loud"
kind = "toggle"
label = "label"
[[setting]]
key = "look"
kind = "choice"
label = "label"
choices = [{ value = "dark", label = "label" }, { value = "light", label = "label" }]
[[setting]]
key = "djs"
kind = "roles"
label = "label"
"#;

fn music(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("voice-play = true")
        .with_settings(SETTINGS)
}

/// What the owner says who was shown the package that is there now.
fn approve(h: &Harness, version: &str, capabilities: &[&str]) -> Body {
    let music = PluginId::parse(MUSIC).and_then(|id| h.plugins.packages.get(&id));
    Body::ApprovePlugin(v2::ApprovePlugin {
        sha512: music.map_or([0; 64], |facts| facts.sha512).to_vec().into(),
        plugin_id: MUSIC.to_owned(),
        version: version.to_owned(),
        capabilities: capabilities.iter().map(ToString::to_string).collect(),
    })
}

fn set(changes: &[(&str, Option<Value>)]) -> Body {
    let changes = changes.iter().map(|(key, value)| v2::PluginSettingChange {
        key: (*key).to_owned(),
        value: value.clone(),
    });
    Body::ConfigurePlugin(v2::ConfigurePlugin {
        plugin_id: MUSIC.to_owned(),
        changes: changes.collect(),
    })
}

fn text(value: &str) -> Option<Value> {
    Some(Value::Text(value.to_owned()))
}

fn secret(value: &str) -> Option<Value> {
    Some(Value::Secret(v2::PluginSecret {
        value: value.to_owned(),
    }))
}

fn channels(ids: &[ChannelId]) -> Body {
    Body::SetPluginChannels(v2::SetPluginChannels {
        plugin_id: MUSIC.to_owned(),
        channel_ids: ids.iter().map(|id| id.0).collect(),
    })
}

fn enable(enabled: bool) -> Body {
    Body::EnablePlugin(v2::EnablePlugin {
        plugin_id: MUSIC.to_owned(),
        enabled,
    })
}

fn remove(keep_files: bool) -> Body {
    Body::RemovePlugin(v2::RemovePlugin {
        plugin_id: MUSIC.to_owned(),
        keep_files,
    })
}

fn log() -> Body {
    Body::FetchPluginLog(v2::FetchPluginLog {
        plugin_id: MUSIC.to_owned(),
    })
}

impl Harness {
    /// The plugin asks something, or tells the server to do it.
    fn ask_music<T>(&mut self, question: impl FnOnce(&mut AskingPlugin<'_>) -> T) -> T {
        let run = self.plugin_run(MUSIC);
        let answer = self.plugin_asks(MUSIC, run, question);
        answer.expect("it is wanted")
    }
}

fn kept(h: &Harness) -> &InstalledPlugin {
    let id = PluginId::parse(MUSIC).expect("an id");
    h.durable().plugins.get(&id).expect("the plugin")
}

/// The state of the one plugin, as its list tells it.
fn state(h: &mut Harness, by: Client) -> PluginState {
    listed(h, by).state()
}

fn listed(h: &mut Harness, by: Client) -> v2::PluginInfo {
    let mut plugins = h.plugin_list(by);
    assert_eq!(plugins.len(), 1);
    plugins.remove(0).info
}

/// All a plugin asks for, in writing.
fn asked(info: &v2::PluginInfo) -> impl Iterator<Item = &str> {
    info.abilities.iter().map(|one| one.capability.as_str())
}

/// Of that, what the owner has not approved.
fn unapproved(info: &v2::PluginInfo) -> Vec<&str> {
    let waits = info.abilities.iter().filter(|one| !one.approved);
    waits.map(|one| one.capability.as_str()).collect()
}

fn last_entry(h: &Harness) -> parties_server::audit::AuditEntry {
    h.world.storage().audit_log(1).expect("the log").remove(0)
}

/// Restarts the server, finds the same, and signs the owner in again.
fn restarted(h: Harness) -> (Harness, Client) {
    let before = h.durable().clone();
    let mut h = h.restart();
    assert_eq!(h.durable(), &before, "a restart changes nothing");
    let owner = h.join(OWNER_SEED, "Owner");
    (h, owner)
}

#[test]
fn a_plugin_waits_for_one_thing_after_the_other_and_every_restart_finds_it_the_same() {
    let (mut h, owner) = Harness::open();
    assert_eq!(h.install(owner, &music("1.0.0")).as_str(), MUSIC);
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsApproval);
    assert_eq!(info.name, "A plugin of the tests");
    assert_eq!(info.summary, "It does nothing");
    assert_eq!((&info.version[..], info.enabled), ("1.0.0", false));
    assert!(asked(&info).eq(["voice-play"]));
    assert_eq!(unapproved(&info), ["voice-play"]);

    let (mut h, owner) = restarted(h);
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    assert_eq!(state(&mut h, owner), PluginState::Off);

    let (mut h, owner) = restarted(h);
    h.ok(owner, enable(true));
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsSettings);
    assert!(info.reason.contains("token"), "{}", info.reason);

    let (mut h, owner) = restarted(h);
    h.ok(owner, set(&[("token", secret("hush"))]));
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::Preparing);
    assert_eq!(info.reason, "is being prepared");

    let (mut h, owner) = restarted(h);
    let general = h.channel("general");
    h.ok(owner, channels(&[general]));
    let (mut h, owner) = restarted(h);
    assert_eq!(listed(&mut h, owner).channel_ids, [general.0]);
    h.ok(owner, enable(false));
    assert_eq!(state(&mut h, owner), PluginState::Off);

    let (mut h, owner) = restarted(h);
    h.ok(owner, remove(false));
    assert!(h.plugin_list(owner).is_empty());
    assert_eq!(h.durable().removed_plugins.len(), 1, "its files are there");
    let mut h = h.restart();
    assert!(
        h.durable().removed_plugins.is_empty(),
        "the start took them"
    );
    let owner = h.join(OWNER_SEED, "Owner");
    assert!(h.plugin_list(owner).is_empty());
    h.check();
}

#[test]
fn every_change_is_in_the_log_once_and_what_changes_nothing_is_not() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    h.install_with(owner, &music("1.0.0"), "we want music")
        .expect("installed");
    let entry = last_entry(&h);
    assert_eq!(entry.action, AuditAction::PluginInstalled);
    assert_eq!(entry.actor, Some(owner.user));
    assert_eq!(entry.reason, "we want music");
    assert_eq!(entry.target_name, MUSIC);
    let steps = [
        (
            approve(&h, "1.0.0", &["voice-play"]),
            AuditAction::PluginApproved,
        ),
        (
            set(&[("greeting", text("hello")), ("volume", text("7"))]),
            AuditAction::PluginConfigured,
        ),
        (channels(&[general]), AuditAction::PluginChannelsSet),
        (enable(true), AuditAction::PluginEnabled),
    ];
    for (request, action) in steps {
        let before = h.world.storage().audit_len().expect("the log");
        h.ok(owner, request.clone());
        let entry = last_entry(&h);
        assert_eq!((entry.action, &entry.target_name[..]), (action, MUSIC));
        assert!(!entry.changes.is_empty());
        h.ok(owner, request);
        let after = h.world.storage().audit_len().expect("the log");
        assert_eq!(after, before + 1, "the second time nothing changed");
    }
    h.ok(owner, remove(true));
    let entry = last_entry(&h);
    assert_eq!(entry.action, AuditAction::PluginRemoved);
    assert_eq!(entry.target_name, MUSIC);
    h.check();
}

#[test]
fn a_setting_takes_what_its_kind_takes_and_all_of_a_request_or_nothing() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    let everyone = h.everyone().0;
    let longer_than_any = "x".repeat(MAX_PLUGIN_SETTING_LEN + 1);
    let unknown_role = format!("{everyone},4242");
    use PluginSettingFault as Fault;
    let refused = [
        (
            "greeting",
            text("more than twenty characters"),
            Fault::TooLong,
        ),
        ("greeting", text(&longer_than_any), Fault::TooLong),
        ("greeting", secret("hello"), Fault::Kind),
        ("token", text("said aloud"), Fault::Kind),
        ("token", secret(""), Fault::NotALine),
        ("volume", text("11"), Fault::OutOfRange),
        ("volume", text("0.5"), Fault::NotAStep),
        ("volume", text("NaN"), Fault::NotANumber),
        ("loud", text("yes"), Fault::NotAValue),
        ("look", text("pink"), Fault::NotAValue),
        ("djs", text("everybody"), Fault::NotAValue),
        ("djs", text(&unknown_role), Fault::NoSuchRole),
        ("tone", text("low"), Fault::Unknown),
        ("origin", text("local"), Fault::Unknown),
    ];
    for (key, value, fault) in refused {
        let body = set(&[("greeting", text("good")), (key, value.clone())]);
        // `greeting` twice is refused for that alone.
        let body = if key == "greeting" {
            set(&[(key, value)])
        } else {
            body
        };
        let status = h.refused_whole(owner, body, StatusCode::Invalid);
        let refusal = status.plugin_setting.expect("it names the setting");
        assert_eq!((&refusal.key[..], refusal.fault()), (key, fault));
    }

    h.ok(
        owner,
        set(&[
            ("greeting", text("hello")),
            ("volume", text("7.0")),
            ("loud", text("true")),
            ("look", text("dark")),
            ("djs", text(&everyone.to_string())),
        ]),
    );
    let settings = &kept(&h).settings;
    assert_eq!(settings["volume"], SettingValue::Plain("7".to_owned()));
    let wire = h.plugin_list(owner).remove(0).settings;
    let value = |key: &str| {
        let setting = wire.iter().find(|setting| setting.key == key);
        setting.expect("the setting").value.clone()
    };
    assert_eq!(value("djs"), everyone.to_string());
    assert_eq!(wire.len(), 6);

    // Back to what the manifest says.
    h.ok(owner, set(&[("volume", None), ("greeting", None)]));
    let wire = h.plugin_list(owner).remove(0).settings;
    let volume = wire.iter().find(|setting| setting.key == "volume");
    let volume = volume.expect("the setting");
    assert_eq!((&volume.value[..], volume.is_set), ("5", false));
    h.check();
}

#[test]
fn a_plugin_whose_package_is_gone_is_off_until_it_is_installed_again() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    h.ok(owner, approve(&h, "1.0.0", &["voice-play"]));
    h.ok(
        owner,
        set(&[("token", secret("hush")), ("greeting", text("hello"))]),
    );
    h.ok(owner, enable(true));
    h.plugins.packages.clear();
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::InstallAgain);
    assert!(info.reason.starts_with("Install it again"));
    assert!(!info.enabled);
    assert!(h.plugin_list(owner)[0].settings.is_empty());
    let entry = last_entry(&h);
    assert_eq!(entry.action, AuditAction::PluginEnabled);
    assert_eq!(entry.actor, None, "nobody turned it off");

    for body in [
        enable(true),
        approve(&h, "1.0.0", &["voice-play"]),
        set(&[("greeting", text("again"))]),
        channels(&[h.channel("general")]),
    ] {
        h.refused_whole(owner, body, StatusCode::FailedPrecondition);
    }
    h.install(owner, &music("1.0.0"));
    assert_eq!(state(&mut h, owner), PluginState::Off);
    h.ok(owner, enable(true));
    assert_eq!(state(&mut h, owner), PluginState::Preparing, "all was kept");

    // It can be removed without its package too.
    h.plugins.packages.clear();
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    h.ok(owner, remove(false));
    h.check();
}

/// The server has just started, and nobody waited for it to read what may be
/// large.
#[test]
fn until_the_packages_are_read_there_is_the_list_and_nothing_else() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    h.ok(owner, enable(true));
    h.world.read_plugins();
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::Checking);
    assert!(info.enabled && !info.reason.is_empty());
    for body in [
        announce(&music("2.0.0").pack()),
        enable(false),
        approve(&h, "1.0.0", &["voice-play"]),
        set(&[("greeting", text("again"))]),
        channels(&[h.channel("general")]),
        remove(false),
    ] {
        h.refused_whole(owner, body, StatusCode::FailedPrecondition);
    }
    h.plugins.serve(&mut h.world, h.now);
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsApproval);
    assert!(info.enabled);
    h.check();
}

/// The ticket for a part says what the package says, and only while a session
/// asks.
#[test]
fn a_part_is_for_whoever_is_there_once_its_package_was_read() {
    let (mut h, owner) = Harness::open();
    let friend = h.join(2, "Friend");
    h.install(owner, &music("1.0.0"));
    let face = facts(&music("1.0.0").pack()).wire().face.clone();
    let face = face.expect("a face");
    let named: [u8; 64] = face.sha512[..].try_into().expect("a hash");
    let ask = |h: &Harness, session, plugin| {
        let ticket = h.world.part_ticket(session, plugin, &named);
        ticket.map_err(|status| status.code())
    };
    let ticket = ask(&h, friend.session, MUSIC).expect("it is off, and there");
    assert_eq!((ticket.plugin.as_str(), ticket.size), (MUSIC, face.size));
    let nobody = SessionId(u64::MAX);
    let gone = Err(StatusCode::NotFound);
    assert_eq!(ask(&h, nobody, MUSIC), gone);
    assert_eq!(ask(&h, friend.session, "org.example.other"), gone);

    h.world.read_plugins();
    let early = Err(StatusCode::FailedPrecondition);
    assert_eq!(ask(&h, friend.session, MUSIC), early);
    h.plugins.serve(&mut h.world, h.now);
    assert!(ask(&h, friend.session, MUSIC).is_ok());

    h.install(owner, &music("2.0.0"));
    assert_eq!(ask(&h, friend.session, MUSIC), gone, "that version is gone");
}

/// It may be whole, so nothing about the plugin is changed.
#[test]
fn a_plugin_whose_package_cannot_be_read_stays_as_it_is() {
    let (mut h, owner) = Harness::open();
    let id = h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    h.ok(owner, enable(true));
    let before = h.durable().clone();
    let entries = h.world.storage().audit_len().expect("the log");
    h.plugins.unreadable.insert(id);
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    assert_eq!(h.durable().plugins, before.plugins);
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::Unreadable);
    assert!(info.enabled && info.reason.contains("cannot be read"));
    assert_eq!(
        h.world.storage().audit_len().expect("the log"),
        entries,
        "nothing happened to it"
    );
    h.refused_whole(owner, enable(true), StatusCode::FailedPrecondition);

    // Installing it again helps now, and so does the next start.
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    assert_eq!(state(&mut h, owner), PluginState::Preparing);
    h.plugins.unreadable.clear();
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    assert_eq!(state(&mut h, owner), PluginState::Preparing);
    h.check();
}
