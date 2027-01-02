//! What Parties remembers of a plugin that ended it
//! (`docs/architecture/21-plugins.md` section 4.4): a client is ended while it
//! has the code of a page, as a crash would, and the next one finds out.

#[path = "support/playing.rs"]
mod playing;
#[path = "support/running.rs"]
mod running;
mod support;

use core::time::Duration;
use std::fmt::Write;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use parties_core::limits::PAGE_NOTES_TIMEOUT;
use parties_core::{CodeStage, EngineConfig, PageCodeName, PluginPageEnd, PluginPageState};
use parties_plugin_api::Package;
use parties_plugin_host::client::{PageHost, PageHostOptions};
use parties_testkit::TestPlugin;
use running::*;
use sha2::{Digest, Sha512};
use support::real::TempDir;
use support::{config, soon};
use tokio::runtime::Builder;
use tokio::sync::oneshot;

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
        TempDir::left_by(self.0.id());
    }
}

/// Has the compiler of this process at work until the sender goes, whoever
/// waits for it.
async fn holds_the_compiler() -> Sender<()> {
    let (lets_go, is_let_go) = channel();
    let (begins, begun) = oneshot::channel();
    let code = Endless {
        waits: Mutex::new(Some((begins, is_let_go))),
        looks: AtomicUsize::new(0),
    };
    tokio::spawn(async move {
        let host = PageHost::new(PageHostOptions::default()).expect("a compiler");
        assert!(host.load(code).await.is_err());
    });
    soon(begun).await.expect("the compiler has it");
    lets_go
}

/// A code that the compiler does not get to read before it is told.
struct Endless {
    waits: Mutex<Option<(oneshot::Sender<()>, Receiver<()>)>>,
    looks: AtomicUsize,
}

impl AsRef<[u8]> for Endless {
    fn as_ref(&self) -> &[u8] {
        // Its length is looked at first, by whoever brings it.
        if self.looks.fetch_add(1, Ordering::Relaxed) > 0
            && let Some((begins, is_let_go)) = self.waits.lock().expect("one looks").take()
        {
            let _ = begins.send(());
            let _ = is_let_go.recv();
        }
        b"no code"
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

/// Why a page does not open: this is what Parties did when it ended.
async fn is_asked(page: &mut Drawer, during: CodeStage) -> PageCodeName {
    match page.ends().await {
        PluginPageEnd::PartiesEnded(end) => {
            assert_eq!(end.during, during);
            end.code
        }
        other => panic!("nobody asks: {other:?}"),
    }
}

/// The next start finds the note, and opens the page only when it is told to.
async fn asks_first(seed: u8, folder: &Path, during: CodeStage) {
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(seed, &plugin, with_notes(folder)).await;
    let member = &party.member;
    assert_eq!(notes_in(folder), 1);
    let mut code = None;
    for _ in 0..2 {
        let mut page = Drawer::new(member, party.activity);
        code = Some(is_asked(&mut page, during).await);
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
    wanted.all_the_same = code;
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
    asks_first(150, &folder, CodeStage::Open).await;
}

/// The host said that it ends, and did not get further: the system was faster.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_was_about_to_close_asks_nothing() {
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    if let Some(folder) = is_ended_here() {
        let party = Party::with(178, &plugin, with_notes(&folder)).await;
        let page = Drawer::opens(&party.member, party.activity).await;
        assert_eq!(notes_in(&folder), 1);
        for client in &party.clients {
            client.engine.will_close();
        }
        has_notes(&folder, 0).await;
        assert!(matches!(page.state(), Some(PluginPageState::Open)));
        println!("{THERE}");
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
    let dir = TempDir::new("notes-closing");
    let folder = dir.file("pages");
    let test = "a_client_that_was_about_to_close_asks_nothing";
    ends_another(test, &folder);
    assert_eq!(notes_in(&folder), 0);
    let party = Party::with(178, &plugin, with_notes(&folder)).await;
    Drawer::opens(&party.member, party.activity).await;
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_ends_while_it_compiles_asks_first() {
    if let Some(folder) = is_ended_here() {
        let plugin = plugin("1.0.0", sketch().to_vec(), 1);
        let party = Party::with(153, &plugin, with_notes(&folder)).await;
        // It gets no further than this, however fast it compiles.
        let _compiler = holds_the_compiler().await;
        let mut page = Drawer::new(&party.member, party.activity);
        let prepares = |page: &Drawer| page.state() == Some(&PluginPageState::Preparing);
        page.until("it is made ready", prepares).await;
        has_notes(&folder, 1).await;
        println!("{THERE}");
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
    let dir = TempDir::new("notes-compiling");
    let folder = dir.file("pages");
    let test = "a_client_that_ends_while_it_compiles_asks_first";
    ends_another(test, &folder);
    asks_first(153, &folder, CodeStage::GettingReady).await;
}

async fn has_notes(folder: &Path, count: usize) {
    let has = async {
        while notes_in(folder) != count {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    soon(has).await;
}

/// The page that had the code compiled is closed, and the other one goes on
/// waiting for the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_pages_wait_for_one_compiler_and_have_one_note() {
    let dir = TempDir::new("notes-shared");
    let folder = dir.file("pages");
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(175, &plugin, with_notes(&folder)).await;
    let compiler = holds_the_compiler().await;
    let prepares = |page: &Drawer| page.state() == Some(&PluginPageState::Preparing);
    let mut first = Drawer::new(&party.member, party.activity);
    first.until("it is made ready", prepares).await;
    has_notes(&folder, 1).await;
    let mut other = Drawer::new(&party.member, party.activity);
    other.until("it is made ready", prepares).await;
    soon(first.page.stop()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(notes_in(&folder), 1);
    drop(compiler);
    other.is_open().await;
    assert_eq!(notes_in(&folder), 1);
    other.page.stop().await;
    assert_eq!(notes_in(&folder), 0);
    party.server.shutdown().await;
}

/// A page whose disk hangs is over all the same, and its note goes when the disk
/// answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_disk_that_hangs_holds_up_no_page_that_ends() {
    let dir = TempDir::new("notes-stuck");
    let folder = dir.file("pages");
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    // So many threads work on disks, and on nothing else that a page needs.
    let threads = 4;
    let runtime = Builder::new_multi_thread()
        .max_blocking_threads(threads)
        .enable_all()
        .build();
    let runtime = runtime.expect("a runtime");
    let config = EngineConfig {
        runtime: Some(runtime.handle().clone()),
        ..with_notes(&folder)
    };
    let party = Party::with(172, &plugin, config).await;
    let page = Drawer::opens(&party.member, party.activity).await;
    let mut disks = Vec::new();
    for _ in 0..threads {
        let (answers, answered) = channel::<()>();
        let (begins, begun) = oneshot::channel();
        runtime.spawn_blocking(move || {
            let _ = begins.send(());
            let _ = answered.recv();
        });
        soon(begun).await.expect("a thread");
        disks.push(answers);
    }
    let began = Instant::now();
    soon(page.page.stop()).await;
    assert!(began.elapsed() >= PAGE_NOTES_TIMEOUT);
    assert_eq!(notes_in(&folder), 1);
    drop(disks);
    has_notes(&folder, 0).await;
    party.server.shutdown().await;
    drop(party.clients);
    runtime.shutdown_background();
}

/// The word of the person is about one code, and holds for that whatever was
/// opened or closed since.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_word_is_about_the_code_it_was_asked_for() {
    let dir = TempDir::new("notes-word");
    let folder = dir.file("pages");
    let first = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(169, &first, with_notes(&folder)).await;
    let (member, activity) = (&party.member, party.activity);
    Drawer::opens(member, activity).await.page.stop().await;
    // Another client ended with each of the two.
    let left = |name: &str, plugin: &TestPlugin, stage: &str| {
        let package = Package::read(&plugin.pack()).expect("a package");
        let code = package.parts().code.as_ref().expect("it has a page");
        let mut hash = String::new();
        for byte in Sha512::digest(code.bytes()) {
            write!(hash, "{byte:02x}").expect("written");
        }
        let text = format!("{}\n{hash}\n{stage}", env!("CARGO_PKG_VERSION"));
        std::fs::write(folder.join(name), text).expect("written");
    };
    let second = plugin("1.1.0", sketch_of(1), 1);
    left("a.note", &first, "open\n");
    left("b.note", &second, "");
    let mut page = Drawer::new(member, activity);
    let code = is_asked(&mut page, CodeStage::Open).await;
    let again = || {
        let mut wanted = wanted(activity);
        wanted.all_the_same = Some(code);
        Drawer::of(member.run_page(wanted)).expect("a page")
    };
    // The answer is for the code the plugin had when it was asked for.
    party.updates(&second, "1.1.0").await;
    is_asked(&mut again(), CodeStage::GettingReady).await;
    assert_eq!(notes_in(&folder), 2);

    // Closed before it ran, and asked for without a word: it is not asked again.
    let third = plugin("1.2.0", sketch().to_vec(), 1);
    party.updates(&third, "1.2.0").await;
    let compiler = holds_the_compiler().await;
    let mut page = again();
    let prepares = |page: &Drawer| page.state() == Some(&PluginPageState::Preparing);
    page.until("it is made ready", prepares).await;
    soon(page.page.stop()).await;
    drop(compiler);
    Drawer::opens(member, activity).await.page.stop().await;
    // That about the other code is still there.
    has_notes(&folder, 1).await;
    party.server.shutdown().await;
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
