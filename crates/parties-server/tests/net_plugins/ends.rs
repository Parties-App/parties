//! Servers that end without being told to while they have plugins. Each is a
//! process of its own: this test program again, which runs the server until it
//! is killed.

use core::time::Duration;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use super::runs::{enable, obedient, turned_on, until};
use super::*;

/// In the program that is the server: the folder of its data.
const FOLDER: &str = "PARTIES_TEST_SERVER_FOLDER";

/// The server, when this program was started as one. As a test it does
/// nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_waits_to_be_killed() {
    let Some(folder) = std::env::var_os(FOLDER) else {
        return;
    };
    let _server = start(Path::new(&folder), test_limits());
    // Nobody forgets it here for ever.
    tokio::time::sleep(2 * LONG).await;
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a server, and kills it as soon as its notes say this.
fn killed_when(dir: &TempDir, noted: impl Fn(&serde_json::Value) -> bool) {
    let program = std::env::current_exe().expect("this program");
    let mut server = Command::new(program);
    server
        .args(["--exact", "ends::a_server_that_waits_to_be_killed"])
        .env(FOLDER, dir.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut server = Killed(server.spawn().expect("a server"));
    let notes = dir.path().join("plugins").join("notes");
    let begin = Instant::now();
    loop {
        // It is not there for a moment while it is replaced.
        let text = std::fs::read_to_string(&notes).unwrap_or_default();
        if serde_json::from_str(&text).is_ok_and(|notes| noted(&notes)) {
            return;
        }
        assert!(server.0.try_wait().expect("a state").is_none(), "it ended");
        assert!(begin.elapsed() < LONG, "never noted; the last was {text}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Whether plugins run on a server that knows of so many ends before.
fn runs_after(ends: usize) -> impl Fn(&serde_json::Value) -> bool {
    move |notes| {
        let known = notes["ends"].as_array().map(Vec::len);
        notes["running"] == true && known == Some(ends)
    }
}

/// The same, and one of them is being prepared.
fn preparing_after(ends: usize) -> impl Fn(&serde_json::Value) -> bool {
    let runs = runs_after(ends);
    move |notes| runs(notes) && notes["preparing"].is_array()
}

/// A server whose plugin is on; stopped as it should be.
async fn with_a_plugin(dir: &TempDir) {
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_whose_preparation_ends_the_server_is_off_at_the_next_start() {
    let dir = TempDir::new("plugin-note");
    with_a_plugin(&dir).await;
    let (server, mut owner) = started(&dir).await;
    owner.ok(enable(MUSIC, false)).await;
    install(&mut owner, &obedient("2.0.0"))
        .await
        .expect("updated");
    owner.ok(enable(MUSIC, true)).await;
    // Stopped while it is compiled: that says nothing about the plugin.
    let (server, mut owner) = restarted(server, &dir).await;
    assert!(list(&mut owner).await[0].info.enabled);
    soon(server.server.shutdown()).await.expect("stopped");
    // The compiler may have been through with it by then.
    std::fs::remove_file(dir.path().join("plugins").join("notes")).expect("removed");

    killed_when(&dir, |notes| notes["preparing"].is_array());
    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!((info.state(), info.enabled), (PluginState::Off, false));
    assert_eq!(
        info.reason,
        "The server ended while it prepared this plugin"
    );

    // It stays off, until the owner tries it again.
    let (server, mut owner) = {
        soon(server.server.shutdown()).await.expect("stopped");
        started(&dir).await
    };
    assert_eq!(list(&mut owner).await[0].info.state(), PluginState::Off);
    owner.ok(enable(MUSIC, true)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_three_ends_nobody_asked_for_all_plugins_are_off() {
    let dir = TempDir::new("plugin-count");
    with_a_plugin(&dir).await;
    // Ends that were asked for do not count, however many.
    for _ in 0..3 {
        let (server, mut owner) = started(&dir).await;
        until(&mut owner, MUSIC, PluginState::Running).await;
        soon(server.server.shutdown()).await.expect("stopped");
    }
    for ends in 0..2 {
        killed_when(&dir, runs_after(ends));
    }
    let (server, mut owner) = started(&dir).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");

    killed_when(&dir, runs_after(2));
    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!(info.state(), PluginState::Off);
    assert!(info.reason.contains("ended three times within ten minutes"));
    owner.ok(enable(MUSIC, true)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    let (server, mut owner) = restarted(server, &dir).await;
    assert!(list(&mut owner).await[0].info.enabled, "it is over");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// As after an update of the server, when each is prepared for the first time
/// and one that runs already ends the server: the note names another one every
/// time, and none of them is the one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_ends_the_server_three_times_at_most_while_others_are_prepared() {
    let dir = TempDir::new("plugin-others");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let all = ["a", "b", "c", "d"].map(|name| format!("org.example.{name}"));
    for id in &all {
        turned_on(&mut owner, id, "hush", "").await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
    std::fs::remove_file(dir.path().join("plugins").join("notes")).expect("removed");

    for ends in 0..3 {
        killed_when(&dir, preparing_after(ends));
    }
    let (server, mut owner) = started(&dir).await;
    let plugins = list(&mut owner).await;
    assert_eq!(plugins.len(), all.len());
    let off = plugins.iter().filter(|plugin| !plugin.info.enabled);
    assert_eq!(off.count(), all.len(), "{plugins:?}");
    let named = plugins.iter().filter(|plugin| {
        let reason = &plugin.info.reason;
        reason == "The server ended while it prepared this plugin"
    });
    assert_eq!(named.count(), 3, "one for each end: {plugins:?}");
    soon(server.server.shutdown()).await.expect("stopped");
}
