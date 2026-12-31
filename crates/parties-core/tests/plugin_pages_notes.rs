//! What Parties remembers of a plugin that ended it
//! (`docs/architecture/21-plugins.md` section 4.4): a client is ended while it
//! has the code of a page, as a crash would, and the next one finds out.

#[path = "support/playing.rs"]
mod playing;
#[path = "support/running.rs"]
mod running;
mod support;

use core::time::Duration;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use parties_core::{EngineConfig, PluginPageEnd, PluginPageState};
use running::*;
use support::config;
use support::real::TempDir;

/// Says to the process that it is the client that is ended: where its notes
/// go.
const NOTES: &str = "PARTIES_TEST_PAGE_NOTES";
/// It says this when it is there.
const THERE: &str = "it is there";

fn with_notes(folder: &Path) -> EngineConfig {
    EngineConfig {
        page_notes: Some(folder.to_owned()),
        ..config()
    }
}

/// The folder, in the process that is ended.
fn is_ended_here() -> Option<PathBuf> {
    std::env::var_os(NOTES).map(PathBuf::from)
}

/// A process that is ended without a word when this goes.
struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs this test once more in a process of its own, and ends that when it
/// says so.
fn ends_another(test: &str, folder: &Path) {
    let this = std::env::current_exe().expect("the path of the tests");
    let mut other = Command::new(this);
    let other = other
        .args(["--exact", test, "--nocapture"])
        .env(NOTES, folder)
        .stdout(Stdio::piped())
        .spawn();
    let mut other = Ended(other.expect("the tests run"));
    let says = BufReader::new(other.0.stdout.take().expect("a pipe"));
    let mut lines = says.lines().map_while(Result::ok);
    // It ends by itself when it cannot get there, and says why.
    assert!(lines.any(|line| line.contains(THERE)), "{test}");
}

/// The next start finds the note, and opens the page only when it is told to.
async fn asks_first(seed: u8, folder: &Path) {
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(seed, &plugin, with_notes(folder)).await;
    let member = &party.member;
    assert_eq!(notes_in(folder), 1);
    for _ in 0..2 {
        let mut page = Drawer::new(member, party.activity);
        assert_eq!(page.ends().await, PluginPageEnd::EndedWhileOpen);
        // Nothing was fetched or compiled for it.
        let is_nothing = |state: &PluginPageState| {
            matches!(
                state,
                PluginPageState::Connecting | PluginPageState::Over(_)
            )
        };
        assert!(page.states.iter().all(is_nothing), "{:?}", page.states);
    }
    let mut wanted = wanted(party.activity);
    wanted.all_the_same = true;
    let mut page = Drawer::of(member.run_page(wanted)).expect("a page");
    page.is_open().await;
    // That of the client before is gone, and this one has its own.
    assert_eq!(notes_in(folder), 1);
    page.page.stop().await;
    assert_eq!(notes_in(folder), 0);
    Drawer::opens(member, party.activity)
        .await
        .page
        .stop()
        .await;
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_ends_while_a_page_is_open_asks_first() {
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    if let Some(folder) = is_ended_here() {
        let party = Party::with(150, &plugin, with_notes(&folder)).await;
        let _page = Drawer::opens(&party.member, party.activity).await;
        println!("{THERE}");
        // Whoever started it ends it.
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
    let dir = TempDir::new("notes-open");
    let folder = dir.file("pages");
    let test = "a_client_that_ends_while_a_page_is_open_asks_first";
    ends_another(test, &folder);
    asks_first(150, &folder).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_ends_while_it_compiles_asks_first() {
    if let Some(folder) = is_ended_here() {
        let plugin = plugin("1.0.0", sketch().to_vec(), 1);
        let party = Party::with(153, &plugin, with_notes(&folder)).await;
        let page = Drawer::new(&party.member, party.activity);
        while notes_in(&folder) == 0 || page.page.state() != PluginPageState::Preparing {
            let is_late = page.page.state() == PluginPageState::Open;
            assert!(!is_late, "it was compiled before anybody looked");
            tokio::task::yield_now().await;
        }
        println!("{THERE}");
        // At once: it is not compiled for long.
        std::process::exit(0);
    }
    let dir = TempDir::new("notes-compiling");
    let folder = dir.file("pages");
    let test = "a_client_that_ends_while_it_compiles_asks_first";
    ends_another(test, &folder);
    asks_first(153, &folder).await;
}

/// Two clients have one folder, and the end of one takes nothing from the
/// other. Another code is not held responsible for the first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_clients_at_a_time_open_the_same_page() {
    let dir = TempDir::new("notes-two");
    let folder = dir.file("pages");
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(156, &plugin, with_notes(&folder)).await;
    let one = Drawer::opens(&party.owner, party.activity).await;
    let other = Drawer::opens(&party.member, party.activity).await;
    assert_eq!(notes_in(&folder), 2);
    one.page.stop().await;
    assert_eq!(notes_in(&folder), 1);
    Drawer::opens(&party.owner, party.activity).await;

    // Closed by somebody while a page is open: none is left.
    for client in &party.clients {
        client.engine.close().await;
    }
    assert_eq!(notes_in(&folder), 0);
    drop(other);
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_opens_without_a_folder_for_its_note() {
    let dir = TempDir::new("notes-none");
    let folder = dir.file("pages");
    std::fs::write(&folder, b"a file is there").expect("written");
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(159, &plugin, with_notes(&folder)).await;
    Drawer::opens(&party.member, party.activity).await;
    party.server.shutdown().await;
}
