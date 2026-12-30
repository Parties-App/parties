//! What the server writes down about its plugins, as it lies on the disk while
//! the server runs, and when that cannot be written.

use core::time::Duration;
use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value as Json, json};
use tokio::time::Instant;

use super::runs::{enable, installed_and_on, obedient_as, turned_on, until};
use super::wire::{key, open_world, restart, transport};
use super::*;

const POKER: &str = "org.example.poker";

fn file(dir: &TempDir) -> PathBuf {
    dir.path().join("plugins").join("notes")
}

/// The notes. They are not there for a moment while they are replaced.
async fn notes(dir: &TempDir) -> Json {
    let begin = Instant::now();
    loop {
        let text = std::fs::read(file(dir)).unwrap_or_default();
        if let Ok(notes) = serde_json::from_slice(&text) {
            return notes;
        }
        assert!(begin.elapsed() < LONG, "there are no notes");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// Waits for notes that say this.
async fn until_noted(dir: &TempDir, mut says: impl FnMut(&Json) -> bool) -> Json {
    let begin = Instant::now();
    loop {
        let notes = notes(dir).await;
        if says(&notes) {
            return notes;
        }
        assert!(begin.elapsed() < LONG, "never noted; the last was {notes}");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// While this is there no notes are written: no file can be made where there is
/// a folder.
struct InTheWay(PathBuf);

impl InTheWay {
    fn of(dir: &TempDir) -> Self {
        let place = dir.path().join("plugins").join("notes-new");
        std::fs::create_dir(&place).expect("a folder");
        Self(place)
    }
}

impl Drop for InTheWay {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// These notes, as a server leaves them that ended for the third time while
/// plugins ran.
fn ended_often(mut notes: Json) -> Json {
    let now = std::time::UNIX_EPOCH.elapsed().expect("after 1970");
    let now = u64::try_from(now.as_millis()).expect("before the end of time");
    notes["ends"] = json!([now - 2, now - 1]);
    notes["running"] = json!(true);
    notes
}

/// Waits until this plugin waits for its notes.
async fn until_not_noted(owner: &mut Raw, id: &str) {
    let info = until(owner, id, PluginState::Failed).await;
    assert_eq!(
        info.reason,
        "the server cannot write to the folder of the plugins"
    );
    assert!(info.retry_in_ms > 0);
}

/// The plugin that is being prepared.
fn preparing(notes: &Json) -> Option<String> {
    notes["preparing"][0].as_str().map(str::to_owned)
}

fn prepared(notes: &Json) -> BTreeSet<String> {
    let prepared = notes["prepared"].as_array().expect("a list");
    let names = prepared.iter().map(|plugin| plugin[0].as_str());
    names.map(|name| name.expect("a name").to_owned()).collect()
}

/// A server that keeps ending is likely to be stopped soon after its start,
/// before it has read its packages. The one after it finds what it found.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_start_found_is_there_for_the_next_when_it_is_stopped_at_once() {
    let dir = TempDir::new("plugin-found");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    // Reading it takes longer than stopping a server.
    let plugin = obedient_as(MUSIC, "1.0.0").with_weight(2 * MIB);
    installed_and_on(&mut owner, &plugin, MUSIC, "hush", "").await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");

    let clean = notes(&dir).await;
    let mut while_preparing = clean.clone();
    while_preparing["preparing"] = clean["prepared"][0].clone();
    while_preparing["prepared"] = json!([]);
    let often = ended_often(clean.clone());
    for (left, reason) in [
        (while_preparing, "while it prepared this plugin"),
        (often, "ended three times within ten minutes"),
    ] {
        std::fs::write(file(&dir), left.to_string()).expect("written");
        let server = start(dir.path(), test_limits());
        soon(server.server.shutdown()).await.expect("stopped");
        let found = notes(&dir).await;
        let is_found = found["ended_preparing"] != json!([]) || found["ended_often"] == true;
        assert!(is_found, "it was stopped before it had read all: {found}");

        let (server, mut owner) = started(&dir).await;
        let info = list(&mut owner).await.remove(0).info;
        assert_eq!((info.state(), info.enabled), (PluginState::Off, false));
        assert!(info.reason.contains(reason), "{}", info.reason);
        // And now it is settled.
        let settled =
            |notes: &Json| notes["ended_preparing"] == json!([]) && notes["ended_often"] == false;
        until_noted(&dir, settled).await;
        owner.ok(enable(MUSIC, true)).await;
        until(&mut owner, MUSIC, PluginState::Running).await;
        let (server, mut owner) = restarted(server, &dir).await;
        until(&mut owner, MUSIC, PluginState::Running).await;
        soon(server.server.shutdown()).await.expect("stopped");
    }
}

/// If the compiler ended the server then, the next one would not know why.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_not_compiled_while_that_cannot_be_written_down() {
    let dir = TempDir::new("plugin-unnoted");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    // That plugins run stands there already.
    turned_on(&mut owner, POKER, "hush", "").await;
    until(&mut owner, POKER, PluginState::Running).await;
    let in_the_way = InTheWay::of(&dir);
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until_not_noted(&mut owner, MUSIC).await;
    drop(in_the_way);
    until(&mut owner, MUSIC, PluginState::Running).await;
    let both = [MUSIC, POKER].map(str::to_owned).into();
    assert_eq!(prepared(&notes(&dir).await), both);
    until(&mut owner, POKER, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

/// If it ended the server then, that end would not count.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_was_prepared_long_ago_does_not_run_unnoted_either() {
    let dir = TempDir::new("plugin-uncounted");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");

    let in_the_way = InTheWay::of(&dir);
    let (server, mut owner) = started(&dir).await;
    until_not_noted(&mut owner, MUSIC).await;
    assert_eq!(notes(&dir).await["running"], false);
    drop(in_the_way);
    until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(notes(&dir).await["running"], true);
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The next start would take any end of the server for the fault of its
/// preparation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_does_not_run_while_the_note_about_its_preparation_cannot_be_taken_away() {
    let dir = TempDir::new("plugin-still-noted");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until_noted(&dir, |notes| preparing(notes).is_some()).await;
    let in_the_way = InTheWay::of(&dir);
    until_not_noted(&mut owner, MUSIC).await;
    assert_eq!(preparing(&notes(&dir).await).as_deref(), Some(MUSIC));
    drop(in_the_way);
    until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(preparing(&notes(&dir).await), None);
    soon(server.server.shutdown()).await.expect("stopped");
}

/// They may say what the server has to be kept from.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_plugin_runs_on_a_server_that_cannot_read_its_notes() {
    let dir = TempDir::new("plugin-unread");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");
    let left = ended_often(notes(&dir).await).to_string();
    std::fs::remove_file(file(&dir)).expect("removed");
    std::fs::create_dir(file(&dir)).expect("a folder cannot be read as a file");

    let (server, mut owner) = started(&dir).await;
    for _ in 0..2 {
        let info = until(&mut owner, MUSIC, PluginState::Failed).await;
        assert!(info.reason.contains("cannot read what it wrote down"));
        assert_eq!((info.enabled, info.retry_in_ms), (true, 0), "it stays on");
        // Turning it off and on again helps nothing.
        owner.ok(enable(MUSIC, false)).await;
        owner.ok(enable(MUSIC, true)).await;
    }
    std::fs::remove_dir(file(&dir)).expect("removed");
    std::fs::write(file(&dir), &left).expect("written");
    soon(server.server.shutdown()).await.expect("stopped");
    let still = std::fs::read_to_string(file(&dir)).expect("the notes");
    assert_eq!(still, left, "nothing was written over them");

    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!((info.state(), info.enabled), (PluginState::Off, false));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A server over this folder whose database refuses everything until it has
/// told the world what it found.
async fn started_while_the_database_refuses(dir: &TempDir) -> TestServer {
    let key = Arc::new(key(200));
    let world = open_world(dir.path(), &key);
    let database = dir.path().join("parties.db");
    let blocker = rusqlite::Connection::open(database).expect("a second connection");
    let lock = blocker.execute_batch("BEGIN IMMEDIATE");
    lock.expect("nobody else writes now");
    let server = restart(dir.path(), world, key, test_limits(), transport(), None);
    let begin = Instant::now();
    let refused = |text: String| !text.contains("\nparties_database_errors_total 0\n");
    while !refused(server.server.metrics_text()) {
        assert!(begin.elapsed() < LONG, "the world was told nothing");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // Time enough to write down that it is settled, which it is not.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(notes(dir).await["ended_often"], true);
    server
}

/// The owner decided after the server had found something: that counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_start_found_is_settled_when_the_database_took_it_however_late() {
    let dir = TempDir::new("plugin-late");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    for id in [MUSIC, POKER] {
        turned_on(&mut owner, id, "hush", "").await;
        until(&mut owner, id, PluginState::Running).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
    let left = ended_often(notes(&dir).await).to_string();
    std::fs::write(file(&dir), left).expect("written");

    // Nobody does anything about them: the next start finds the same.
    let server = started_while_the_database_refuses(&dir).await;
    soon(server.server.shutdown()).await.expect("stopped");
    assert_eq!(notes(&dir).await["ended_often"], true);

    let server = started_while_the_database_refuses(&dir).await;
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    for plugin in list(&mut owner).await {
        assert_eq!(plugin.info.state(), PluginState::Off);
    }
    owner.ok(enable(MUSIC, true)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(notes(&dir).await["ended_often"], false);

    let (server, mut owner) = restarted(server, &dir).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    let info = until(&mut owner, POKER, PluginState::Off).await;
    assert!(info.reason.contains("ended three times within ten minutes"));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The compiler does not stop half way: it can still end the server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_note_stays_until_the_compiler_is_through_with_a_plugin_that_was_turned_off() {
    let dir = TempDir::new("plugin-off-noted");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    until_noted(&dir, |notes| preparing(notes).is_some()).await;
    owner.ok(enable(MUSIC, false)).await;
    let state = list_now(&mut owner).await.remove(0).info.state();
    assert_eq!(state, PluginState::Off);
    let still = notes(&dir).await;
    assert_eq!(preparing(&still).as_deref(), Some(MUSIC), "{still}");
    let through = until_noted(&dir, |notes| preparing(notes).is_none()).await;
    assert_eq!(prepared(&through), [MUSIC.to_owned()].into());
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The note names one plugin, so the next has to wait until the one before is
/// known to do no harm.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plugins_are_prepared_one_after_the_other() {
    let dir = TempDir::new("plugin-turns");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let both = BTreeSet::from([MUSIC, POKER].map(str::to_owned));
    for id in &both {
        turned_on(&mut owner, id, "hush", "").await;
    }
    for id in &both {
        until(&mut owner, id, PluginState::Running).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
    // As if another version of the server had prepared them: now both are
    // wanted at the same time.
    std::fs::remove_file(file(&dir)).expect("removed");

    let server = start(dir.path(), test_limits());
    let mut seen = BTreeSet::new();
    until_noted(&dir, |notes| {
        if let Some(now) = preparing(notes) {
            let mut before = seen.iter().filter(|one| **one != now);
            let prepared = prepared(notes);
            assert!(before.all(|one| prepared.contains(one)), "{notes}");
            seen.insert(now);
        }
        prepared(notes) == both
    })
    .await;
    assert_eq!(seen, both, "each was prepared for the first time");
    soon(server.server.shutdown()).await.expect("stopped");
}
