//! Every end of the client that somebody wants takes the notes about the pages
//! of plugins away (`docs/architecture/21-plugins.md` section 4.4), before
//! anything of it that may take longer: a page runs in the shell, its plugin
//! on a real server.

mod support;

// The plugins and how they are built, as the host of plugins has them.
#[path = "../../../crates/parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parties_core::{Connect, Engine, HeadlessPlatform, ServerRef, SessionHandle};
use parties_desktop::instance::{self, Claim, ClaimError, Delivery, Handover};
use parties_desktop::paths::DataDir;
use parties_desktop::services::{TrayEvent, fake::Fakes};
use parties_desktop::shell::{MAX_UI_JOBS, SYSTEM_WAITS, Shell};
use parties_identity::{Host, JoinLink, PhraseV2};
use parties_proto::v2::{self, ChannelKind};
use parties_store::{IdentitySecret, MemoryKeystore, NewKey, Store, Timestamp};
use parties_testkit::TestPlugin;
use parties_transport::handshake::client::ClientInfo;
use parties_ui::Command;
use parties_ui::commands::ActivityCommand;
use parties_ui::model::{PageStands, Prompt, RoomId};
use support::{STEP, TestServer, join_party, make_identity, setup, shows, soon, start, until};
use wit_component::ComponentEncoder;

const SKETCH: &str = "org.example.sketch";

/// So soon that nothing was waited for.
const AT_ONCE: Duration = Duration::from_secs(1);

fn sketch() -> TestPlugin {
    let module = guest::building::build("sketch", "wasm32-unknown-unknown");
    let encoder = ComponentEncoder::default().module(&module);
    let page = encoder.and_then(|encoder| encoder.validate(true).encode());
    TestPlugin::new(SKETCH, "1.0.0")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(concat!(
            "[activity]\nchannels = [\"voice\"]\nopens = \"page\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n"
        ))
        .with_texts("name = Sketch\nsummary = Draws.\nlabel = Obey\n")
        .with_server(guest::escape())
        .with_file("client.wasm", page.expect("a component"))
}

/// The owner of a new party, past any window.
async fn owner(server: &TestServer) -> (Engine, SessionHandle) {
    let keystore = Arc::new(MemoryKeystore::new());
    let mut store = Store::open_in_memory().expect("a database");
    let phrase = PhraseV2::from_entropy(&[7; 16]).expect("a phrase");
    let key = NewKey::Device {
        secret: &IdentitySecret::from_phrase(phrase),
        label: "This device",
    };
    let now = Timestamp::from_unix_millis(1_760_000_000_000);
    store.add_key(&*keystore, key, now).expect("an identity");
    let info = ClientInfo {
        name: "parties-desktop tests".to_owned(),
        version: "0".to_owned(),
        platform: "test".to_owned(),
    };
    let platform = HeadlessPlatform::new(keystore, info);
    let engine = Engine::new(Arc::new(platform), store).expect("inside a runtime");
    let link = JoinLink::new(
        Host::parse(&server.address.ip().to_string()).expect("a host"),
        server.address.port(),
        Some(server.claim.clone()),
        server.key.public_key(),
    );
    let link = link.expect("a join link");
    let connected = soon(engine.connect(ServerRef::link(&link).expect("a link"))).await;
    let Connect::Connected(session) = connected.expect("the server admits it") else {
        panic!("a link vouches for the key");
    };
    let session = engine.session(session).expect("it is there");
    (engine, session)
}

/// Has the plugin in the party, on in its voice channel. Returns that one.
async fn install(owner: &SessionHandle) -> u64 {
    soon(owner.install_plugin(sketch().pack().into()))
        .await
        .expect("installed");
    let listed = soon(owner.list_plugins("en")).await.expect("a list");
    soon(owner.request(listed.plugins[0].approval()))
        .await
        .expect("approved");
    let state = owner.state();
    let mut channels = state.channels.values();
    let voice = channels.find(|channel| channel.kind() == ChannelKind::Voice);
    let room = voice.expect("a new party has one").id;
    let channels = v2::SetPluginChannels {
        plugin_id: SKETCH.to_owned(),
        channel_ids: vec![room],
    };
    soon(owner.request(channels)).await.expect("on there");
    let enable = v2::EnablePlugin {
        plugin_id: SKETCH.to_owned(),
        enabled: true,
    };
    soon(owner.request(enable)).await.expect("turned on");
    room
}

/// A client with the page of an activity open.
struct Playing {
    shell: Shell,
    fakes: Fakes,
    notes: PathBuf,
    server: TestServer,
    _owner: Engine,
    _dirs: [tempfile::TempDir; 2],
}

impl Playing {
    async fn start() -> Self {
        let dirs = [(); 2].map(|()| tempfile::tempdir().expect("a directory"));
        let server = TestServer::start(dirs[0].path());
        let (engine, owner) = owner(&server).await;
        let room = install(&owner).await;
        let code = soon(owner.request(v2::CreateJoinCode::default())).await;

        let fakes = Fakes::new();
        let shell = start(setup(dirs[1].path(), false), &fakes).await;
        make_identity(&shell).await;
        let party = join_party(&shell, code.expect("a join code").code).await;
        let model = shell.model();
        let room = RoomId(room);
        model.dispatch(Command::JoinRoom(room));
        shows(&model, "what the room offers", |state| {
            state.me.room.is_some() && state.activities.offered
        })
        .await;
        model.dispatch(Command::Activities(ActivityCommand::Start {
            party,
            room,
            plugin: SKETCH.to_owned(),
        }));
        shows(&model, "the question about the plugin", |state| {
            matches!(state.prompt, Some(Prompt::Confirm(_)))
        })
        .await;
        model.dispatch(Command::AcceptPrompt);
        shows(&model, "an open page", |state| {
            let page = state.activities.page.as_ref();
            page.is_some_and(|page| page.stands == PageStands::Open)
        })
        .await;
        let notes = DataDir::custom(dirs[1].path().to_owned()).page_notes();
        assert_eq!(notes_in(&notes), 1, "a client that crashed now would ask");
        Self {
            shell,
            fakes,
            notes,
            server,
            _owner: engine,
            _dirs: dirs,
        }
    }

    /// The notes go, sooner than anything that waits.
    async fn has_no_notes_at_once(&self) {
        let began = Instant::now();
        until("no notes", || notes_in(&self.notes) == 0).await;
        assert!(began.elapsed() < AT_ONCE, "{:?}", began.elapsed());
    }

    async fn stop(self) {
        soon(self.shell.stop()).await;
        self.server.shutdown().await;
    }
}

fn notes_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter(|entry| entry.path().extension() == Some("note".as_ref()))
        .count()
}

/// What a thread of its own hears of the tray, as on Linux, while the thread of
/// the window does nothing and has more to do than it can be given.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_goes_past_the_jobs_of_a_busy_window() {
    let data = tempfile::tempdir().expect("a directory");
    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    shell.window_started(Arc::new(|| {}));
    for _ in 0..=MAX_UI_JOBS {
        shell.post_tray_event(TrayEvent::Open);
    }
    shell.post_tray_event(TrayEvent::Quit);
    assert!(fakes.window.has_quit());
    soon(shell.stop()).await;
}

/// The client takes its time to start, and an installer that asked it to close
/// has gone when it begins to listen: it closes all the same.
// macOS no longer says whose a message is once its sender has gone, so it is refused there.
#[cfg(not(target_os = "macos"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wish_that_waited_in_the_pipe_is_heard() {
    let data = tempfile::tempdir().expect("a directory");
    let name = instance::pipe_name(data.path());
    let Claim::Primary(listener) = instance::claim(&name).expect("claimed") else {
        panic!("nobody else has this directory");
    };
    let gave_up = soon(instance::hand_over(&name, &Handover::Close)).await;
    assert!(gave_up.is_err(), "{gave_up:?}");

    let fakes = Fakes::new();
    let shell = start(setup(data.path(), false), &fakes).await;
    let hears = shell.clone();
    let serving = tokio::spawn(listener.serve(move |handover| hears.handover(handover)));
    until("the end", || fakes.window.has_quit()).await;
    serving.abort();
    soon(shell.stop()).await;
}

/// Who starts the client again after somebody wanted its end is not left with
/// nothing, whether its window is there by then or not: the start waits for
/// the end and runs itself. It does not wait for ever for one that hangs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_after_a_wish_to_end_runs_itself() {
    for has_window in [true, false] {
        let data = tempfile::tempdir().expect("a directory");
        let name = instance::pipe_name(data.path());
        let Claim::Primary(listener) = instance::claim(&name).expect("claimed") else {
            panic!("nobody else has this directory");
        };
        let fakes = Fakes::new();
        let shell = start(setup(data.path(), false), &fakes).await;
        if has_window {
            shell.window_started(Arc::new(|| {}));
        }
        let hears = shell.clone();
        let serving = tokio::spawn(listener.serve(move |handover| hears.handover(handover)));
        let asked = soon(instance::hand_over(&name, &Handover::Close)).await;
        assert_eq!(asked.expect("an answer"), Delivery::Taken, "{has_window}");

        let begins = |patience| instance::claim_or_hand_over(&name, &Handover::Activate, patience);
        let gave_up = soon(begins(Duration::from_millis(300))).await;
        assert!(
            matches!(gave_up, Err(ClaimError::Stuck(_))),
            "{has_window}: {gave_up:?}"
        );
        let goes = async {
            shell.window_closed();
            serving.abort();
        };
        let (began, ()) = soon(async { tokio::join!(begins(STEP), goes) }).await;
        assert!(
            matches!(began, Ok(instance::Start::Primary(_))),
            "{has_window}: {began:?}"
        );
        soon(shell.stop()).await;
    }
}

/// Nothing stops the client here: its window would have to close first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quit_in_the_tray_takes_the_notes_before_the_window_closes() {
    let playing = Playing::start().await;
    playing.shell.tray_event(TrayEvent::Quit);
    playing.has_no_notes_at_once().await;
    assert!(playing.fakes.window.has_quit());
    playing.stop().await;
}

/// The system waits for the client, and not longer than it was told.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_end_of_the_session_is_quit_and_is_held_up_for_no_longer_than_said() {
    let playing = Playing::start().await;
    let ends = |patience: Duration| {
        let shell = playing.shell.clone();
        tokio::task::spawn_blocking(move || {
            let began = Instant::now();
            (shell.quit_within(patience), began.elapsed())
        })
    };
    let patience = Duration::from_millis(300);
    let waits = ends(patience);
    playing.has_no_notes_at_once().await;
    let (has_stopped, took) = soon(waits).await.expect("no panic");
    assert!(!has_stopped, "nobody stopped it");
    assert!(took >= patience && took < patience + AT_ONCE, "{took:?}");
    assert!(playing.fakes.window.has_quit());

    let waits = ends(STEP);
    soon(playing.shell.stop()).await;
    let (has_stopped, took) = soon(waits).await.expect("no panic");
    assert!(has_stopped, "it stopped");
    assert!(took < STEP / 2, "{took:?}");
    playing.stop().await;
}

/// Something of the shell is not done when the window closed, which may take
/// longer than the system gives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_that_waits_takes_the_notes_before() {
    let playing = Playing::start().await;
    let busy = playing.shell.core().expect("it runs");
    let is_done = AtomicBool::new(false);
    let stops = async {
        playing.shell.stop().await;
        is_done.store(true, Ordering::Relaxed);
    };
    let looks = async {
        playing.has_no_notes_at_once().await;
        let is_done = is_done.load(Ordering::Relaxed);
        assert!(!is_done, "it waits for what is under way");
        drop(busy);
    };
    soon(async { tokio::join!(stops, looks) }).await;
    playing.stop().await;
}

/// Windows gives a program five seconds.
#[test]
fn the_system_gets_its_answer_with_room_to_spare() {
    assert!(SYSTEM_WAITS <= Duration::from_secs(5) * 3 / 4);
}
