//! Which plugins the world wants to run, what it makes of what became of
//! them, and whom it tells. What runs them is played by the test.

use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::Usage;
use parties_proto::plugins::turned_all_off;
use parties_proto::v2::{
    self, PluginCause, PluginState, StatusCode, client_frame::Body, event, response::Payload,
};
use parties_server::plugins::{FailedBecause, OffBecause, Packages, RunState};
use parties_testkit::TestPlugin;

use super::common::plugins::runs;
use super::common::temp::TempDatabase;
use super::common::{Client, Harness, Login, OWNER_SEED, config};
use super::{MUSIC, enable, kept, last_entry, listed, log, remove, restarted, set, state, text};

/// A plugin that asks for nothing and needs nothing.
fn plain(version: &str) -> TestPlugin {
    let setting = "[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n";
    TestPlugin::new(MUSIC, version).with_settings(setting)
}

fn takes_some() -> RunState {
    let usage = Usage {
        memory: 1,
        memory_limit: 2,
        disk: Some(3),
        disk_limit: 4,
        processor: Duration::from_millis(5),
        running: Duration::from_millis(6),
    };
    runs(usage, |_| ())
}

fn failed(h: &Harness, after_ms: Option<u64>) -> RunState {
    RunState::Failed {
        because: FailedBecause::Plugin,
        reason: "the plugin does not answer".to_owned(),
        retry_at: after_ms.map(|after| parties_perm::Timestamp(h.now.0 + after)),
    }
}

/// A server on which the plugin runs.
fn running() -> (Harness, Client) {
    let (mut h, owner) = Harness::open();
    h.install(owner, &plain("1.0.0"));
    h.ok(owner, enable(true));
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, takes_some());
    (h, owner)
}

fn told(h: &Harness, client: Client, from: usize) -> Vec<&'static str> {
    let mut kinds = h.mirror(client).kinds_since(from);
    kinds.retain(|kind| kind.starts_with("Plugin"));
    kinds
}

#[test]
fn the_list_says_what_became_of_a_run_and_what_it_takes() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &plain("1.0.0"));
    assert!(h.plugins.runs.wanted.is_empty(), "it is off");
    h.ok(owner, enable(true));
    assert_eq!(state(&mut h, owner), PluginState::Preparing);
    let run = h.plugin_run(MUSIC);

    h.plugin_became(MUSIC, run, takes_some());
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::Running);
    let usage = v2::PluginUsage {
        memory: 1,
        memory_limit: 2,
        disk: 3,
        disk_limit: 4,
        processor_ms: 5,
        running_ms: 6,
    };
    assert_eq!(info.usage, Some(usage));

    let fault = failed(&h, Some(30_000));
    h.plugin_became(MUSIC, run, fault);
    h.advance(10_000);
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::Failed);
    assert_eq!(info.reason, "the plugin does not answer");
    assert_eq!((info.retry_in_ms, info.usage), (20_000, None));
    assert_eq!(info.cause(), PluginCause::Fault);
    let fault = failed(&h, None);
    h.plugin_became(MUSIC, run, fault);
    assert_eq!(listed(&mut h, owner).retry_in_ms, 0);
    h.check();
}

#[test]
fn what_becomes_of_a_run_nobody_wants_any_more_is_left_out() {
    let (mut h, owner) = running();
    let first = h.plugin_run(MUSIC);
    h.ok(owner, enable(false));
    assert!(h.plugins.runs.wanted.is_empty());
    h.plugin_became(MUSIC, first, takes_some());
    assert_eq!(state(&mut h, owner), PluginState::Off);

    h.ok(owner, enable(true));
    let second = h.plugin_run(MUSIC);
    assert_ne!(first, second, "it is another run");
    let late = failed(&h, None);
    h.plugin_became(MUSIC, first, late);
    assert_eq!(state(&mut h, owner), PluginState::Preparing);

    // Another package is another run, other settings are not.
    h.ok(owner, set(&[("greeting", text("hello"))]));
    let wanted = h.plugins.runs.wanted.values().next().expect("one");
    assert_eq!((wanted.id, wanted.configuration), (second, 1));
    h.install(owner, &plain("2.0.0"));
    assert_ne!(h.plugin_run(MUSIC), second);
    h.check();
}

#[test]
fn who_runs_is_told_to_clients_that_know_plugins_and_to_no_other() {
    let (mut h, owner) = running();
    let bob = h.join(2, "Bob");
    assert_eq!(h.mirror(bob).plugins[MUSIC].version, "1.0.0");
    let old = Login {
        without_features: true,
        ..Login::named("Ada")
    };
    let ada = h.login(3, &old).expect("a member");
    assert!(h.mirror(ada).plugins.is_empty());

    let from = h.mark(bob);
    h.install(owner, &plain("2.0.0"));
    assert_eq!(told(&h, bob, from), ["PluginRemoved"]);
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, takes_some());
    assert_eq!(h.mirror(bob).plugins[MUSIC].version, "2.0.0");
    // The same again is nothing new.
    h.plugin_became(MUSIC, run, takes_some());
    assert_eq!(told(&h, bob, from), ["PluginRemoved", "PluginChanged"]);

    let fault = failed(&h, Some(5000));
    h.plugin_became(MUSIC, run, fault);
    assert!(h.mirror(bob).plugins.is_empty());
    h.plugin_became(MUSIC, run, takes_some());
    h.ok(owner, enable(false));
    assert!(h.mirror(bob).plugins.is_empty());
    assert_eq!(told(&h, bob, from).len(), 5);
    assert!(told(&h, ada, 0).is_empty());
    h.disconnect(ada);
    h.check();
}

#[test]
fn a_removed_plugin_ends_and_its_files_are_to_go() {
    let (mut h, owner) = running();
    let from = h.mark(owner);
    h.ok(owner, remove(true));
    assert_eq!(told(&h, owner, from), ["PluginRemoved"]);
    let runs = &h.plugins.runs;
    assert!(runs.wanted.is_empty());
    let gone: Vec<_> = runs.gone.iter().collect();
    assert_eq!(gone.len(), 1);
    let (id, first) = (gone[0].0.as_str(), *gone[0].1);
    assert_eq!((id, first.keep_files), (MUSIC, true));
    // It is the same removal, whatever else is said meanwhile.
    h.install(owner, &TestPlugin::new("org.example.other", "1.0.0"));
    assert_eq!(h.plugins.runs.gone.values().next(), Some(&first));
    h.plugin_files_gone();
    assert!(h.plugins.runs.gone.is_empty());
    // And another one the next time.
    h.install(owner, &plain("1.0.0"));
    h.ok(owner, remove(true));
    let second = *h.plugins.runs.gone.values().next().expect("one");
    assert_ne!(second.number, first.number);
    h.check();
}

/// What the start before this one did not survive is off, and stays off
/// until somebody turns it on again.
#[test]
fn a_plugin_that_may_have_ended_the_server_is_off_and_the_owner_reads_why() {
    for because in [OffBecause::EndedPreparing, OffBecause::EndedOften] {
        let (mut h, owner) = running();
        h.install(owner, &TestPlugin::new("org.example.other", "1.0.0"));
        let id = kept(&h).id.clone();
        h.plugins.found = Some((because, id));
        let mut h = h.restart();
        h.plugins.found = None;
        assert!(h.plugins.runs.wanted.is_empty());
        let entry = last_entry(&h);
        assert_eq!((entry.actor, &entry.reason[..]), (None, because.words()));

        let mut h = h.restart();
        let owner = h.join(OWNER_SEED, "Owner");
        let info = h.plugin_list(owner).remove(0).info;
        assert_eq!(info.state(), PluginState::Off);
        assert!(!info.enabled);
        assert_eq!(info.reason, because.words());
        let cause = match because {
            OffBecause::EndedPreparing => PluginCause::EndedPreparing,
            OffBecause::EndedOften => PluginCause::EndedOften,
        };
        assert_eq!(info.cause(), cause);
        // Off, and the others with it: that is said over all of them.
        let all_off = turned_all_off(&h.plugin_list(owner));
        assert_eq!(all_off, because == OffBecause::EndedOften);

        h.ok(owner, enable(true));
        h.ok(owner, enable(false));
        let info = h.plugin_list(owner).remove(0).info;
        assert_eq!(
            (info.state(), &info.reason[..]),
            (PluginState::Off, "is off")
        );
        assert_eq!(info.cause(), PluginCause::TurnedOff);
        assert!(!turned_all_off(&h.plugin_list(owner)));
        h.check();
    }
}

/// It is off already. Whoever turns it off all the same has read why, and
/// nothing is left to say, also after a restart.
#[test]
fn turning_off_what_the_server_turned_off_settles_it() {
    for because in [OffBecause::EndedPreparing, OffBecause::EndedOften] {
        let (mut h, _) = running();
        let id = kept(&h).id.clone();
        h.plugins.found = Some((because, id));
        let mut h = h.restart();
        h.plugins.found = None;
        let owner = h.join(OWNER_SEED, "Owner");
        let info = h.plugin_list(owner).remove(0).info;
        assert_ne!(info.cause(), PluginCause::TurnedOff);

        h.ok(owner, enable(false));
        let settled = last_entry(&h);
        assert!(settled.actor.is_some(), "somebody did it: {settled:?}");
        // Once more changes nothing.
        h.ok(owner, enable(false));
        assert_eq!(last_entry(&h).id, settled.id);
        let (mut h, owner) = restarted(h);
        let info = h.plugin_list(owner).remove(0).info;
        assert_eq!(info.state(), PluginState::Off);
        assert_eq!(info.cause(), PluginCause::TurnedOff);
        assert!(!turned_all_off(&h.plugin_list(owner)));
        h.check();
    }
}

/// The owner took it back while it was prepared, and the server ended all the
/// same: turning it on again would end it once more.
#[test]
fn a_plugin_that_was_turned_off_while_it_ended_the_server_says_so() {
    let (mut h, owner) = running();
    h.ok(owner, enable(false));
    let id = kept(&h).id.clone();
    for (because, reason) in [
        // It was off: this one was not turned off for it.
        (OffBecause::EndedOften, "is off"),
        (
            OffBecause::EndedPreparing,
            OffBecause::EndedPreparing.words(),
        ),
    ] {
        h.plugins.found = Some((because, id.clone()));
        h = h.restart();
        let owner = h.join(OWNER_SEED, "Owner");
        let info = h.plugin_list(owner).remove(0).info;
        assert_eq!((info.state(), &info.reason[..]), (PluginState::Off, reason));
    }
    // A start that finds the same once more has nothing to add.
    let entry = last_entry(&h);
    assert_eq!(entry.reason, OffBecause::EndedPreparing.words());
    let h = h.restart();
    assert_eq!(last_entry(&h).id, entry.id);
    h.check();
}

/// What protects the server does not wait for the database: the plugin is off
/// until somebody turns it on.
#[test]
fn a_plugin_that_ended_the_server_is_off_also_when_nothing_can_be_written() {
    let file = TempDatabase::new("plugin-unwritten");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    h.install(owner, &plain("1.0.0"));
    h.ok(owner, enable(true));
    let id = kept(&h).id.clone();
    for ended_often in [false, true] {
        let blocker = rusqlite::Connection::open(&file.0).expect("a second connection");
        blocker
            .execute_batch("BEGIN IMMEDIATE")
            .expect("the write lock");
        let packages = Packages {
            read: h.plugins.packages.values().cloned().collect(),
            ended_preparing: (!ended_often).then(|| id.clone()).into_iter().collect(),
            ended_often,
            ..Packages::default()
        };
        h.world.read_plugins();
        let outcome = h.world.serve_plugins(packages, &[], h.now);
        assert!(outcome.storage_error.is_some());
        let runs = outcome.plugins.expect("the start says who");
        assert!(runs.wanted.is_empty());
        assert!(!runs.settled, "the next start finds it again");
        blocker.execute_batch("ROLLBACK").expect("released");
        drop(blocker);

        // Something else about the plugin changes nothing about that, and
        // takes it to the database.
        let because = if ended_often {
            OffBecause::EndedOften
        } else {
            OffBecause::EndedPreparing
        };
        h.ok(owner, set(&[("greeting", text(because.words()))]));
        assert!(h.plugins.runs.wanted.is_empty());
        assert!(h.plugins.runs.settled);
        let info = h.plugin_list(owner).remove(0).info;
        assert_eq!((info.enabled, &info.reason[..]), (false, because.words()));
        h.check();
        h.ok(owner, enable(true));
        assert_eq!(h.plugins.runs.wanted.len(), 1);
        h.check();
    }
}

/// What the start found is over with the first change the database takes: it
/// has to have all of it then, or the next start would know nothing of the
/// others.
#[test]
fn what_the_database_refused_at_a_start_goes_with_the_next_change_of_any_plugin() {
    const OTHER: &str = "org.example.other";
    let on = |id: &str, enabled| {
        Body::EnablePlugin(v2::EnablePlugin {
            plugin_id: id.to_owned(),
            enabled,
        })
    };
    let change = [
        on(OTHER, true),
        Body::RemovePlugin(v2::RemovePlugin {
            plugin_id: OTHER.to_owned(),
            keep_files: false,
        }),
    ];
    for (removes, change) in change.into_iter().enumerate() {
        let file = TempDatabase::new(&format!("plugin-together-{removes}"));
        let mut h = Harness::over(file.open(), config());
        let owner = h.join(OWNER_SEED, "Owner");
        h.install(owner, &plain("1.0.0"));
        h.install(owner, &TestPlugin::new(OTHER, "1.0.0"));
        for id in [MUSIC, OTHER] {
            h.ok(owner, on(id, true));
        }
        let blocker = rusqlite::Connection::open(&file.0).expect("a second connection");
        let lock = blocker.execute_batch("BEGIN IMMEDIATE");
        lock.expect("the write lock");
        let packages = Packages {
            read: h.plugins.packages.values().cloned().collect(),
            ended_often: true,
            ..Packages::default()
        };
        h.world.read_plugins();
        let outcome = h.world.serve_plugins(packages, &[], h.now);
        assert!(outcome.storage_error.is_some());
        // As long as it refuses, nothing is settled.
        let request = v2::ClientFrame {
            request_id: 1,
            reason: String::new(),
            body: Some(change.clone()),
        };
        let refused = h.world.handle(owner.session, request, h.now);
        assert!(refused.outcome.storage_error.is_some());
        assert!(refused.outcome.plugins.is_none(), "nothing has changed");
        blocker.execute_batch("ROLLBACK").expect("released");
        drop(blocker);
        h.ok(owner, change);
        assert!(h.plugins.runs.settled);

        // The next start is told of nothing.
        let h = h.restart();
        let music = kept(&h);
        assert_eq!(
            (music.enabled, music.off_because),
            (false, Some(OffBecause::EndedOften))
        );
        let log = h.world.storage().audit_log(10).expect("the log");
        let words = OffBecause::EndedOften.words();
        let turned_off = log.iter().filter(|entry| entry.reason == words);
        assert_eq!(turned_off.count(), 2, "both are in the log");
        let wanted: Vec<_> = h.plugins.runs.wanted.keys().map(PluginId::as_str).collect();
        assert_eq!(wanted, [OTHER][removes..]);
        h.check();
    }
}

/// Only the one that was prepared is off for it; all are when nobody knows
/// which one it was.
#[test]
fn the_others_go_on_unless_nobody_knows_which_one_it_was() {
    for (because, wanted) in [(OffBecause::EndedPreparing, 1), (OffBecause::EndedOften, 0)] {
        let (mut h, owner) = running();
        h.install(owner, &TestPlugin::new("org.example.other", "1.0.0"));
        h.ok(
            owner,
            Body::EnablePlugin(v2::EnablePlugin {
                plugin_id: "org.example.other".to_owned(),
                enabled: true,
            }),
        );
        assert_eq!(h.plugins.runs.wanted.len(), 2);
        h.plugins.found = Some((because, kept(&h).id.clone()));
        let h = h.restart();
        assert_eq!(h.plugins.runs.wanted.len(), wanted, "{because:?}");
    }
}

#[test]
fn the_log_of_a_plugin_is_there_until_the_plugin_is_removed() {
    let (mut h, owner) = running();
    let Some(Payload::FetchPluginLog(answer)) = h.ok(owner, log()) else {
        panic!("a log");
    };
    assert!(answer.lines.is_empty(), "nobody wrote anything");
    h.ok(owner, enable(false));
    h.ok(owner, log());
    h.ok(owner, remove(false));
    h.refused_whole(owner, log(), StatusCode::NotFound);
}

/// A plugin that is on, starts with the server.
#[test]
fn a_start_wants_every_plugin_that_is_on() {
    let (h, _) = running();
    let mut h = h.restart();
    assert_eq!(h.plugins.runs.wanted.len(), 1);
    let owner = h.join(OWNER_SEED, "Owner");
    assert!(h.mirror(owner).plugins.is_empty(), "it does not run yet");
    let from = h.mark(owner);
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, takes_some());
    let last = h.mirror(owner).events[from..].last().expect("an event");
    assert!(matches!(last.body, Some(event::Body::PluginChanged(_))));
    h.check();
}
