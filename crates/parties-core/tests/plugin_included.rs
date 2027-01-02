//! Plugins that come with the server, added through the call that sends a file
//! too (`docs/architecture/21-plugins.md` section 6.2).

#[path = "support/playing.rs"]
mod playing;
#[path = "support/plugin_owner.rs"]
mod plugin_owner;
mod support;

use core::time::Duration;
use std::sync::{Arc, Mutex};

use parties_core::{
    AddPluginError, AddStep, EngineConfig, InstalledPlugin, PluginFile, PluginList, RequestError,
    SessionHandle, TransferError,
};
use parties_proto::bulk;
use parties_proto::bytes::Bytes;
use parties_proto::codes::CloseCode;
use parties_proto::plugins::{ListedPlugin, PluginListing, page};
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::response::Payload;
use parties_proto::v2::{self, PluginConflict, PluginState, Status, StatusCode};
use playing::MUSIC;
use plugin_owner::{Party, quiet};
use support::real::{RealServer, TempDir};
use support::{Client, Peer, TestServer, config, snapshot, soon, wait_for};

/// The list, once the server has read what it comes with.
async fn offered(owner: &SessionHandle) -> PluginList {
    soon(async {
        loop {
            let list = owner.list_plugins("de").await.expect("a list");
            if !list.included.is_empty() {
                return list;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

async fn party(seed: u8, version: &str) -> Party {
    let server = RealServer::start_coming_with(seed, &[quiet(version).pack()]);
    Party::on(server, seed).await
}

/// It is asked about like a file, and then there, approved and off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_comes_with_the_server_is_added_and_not_turned_on() {
    let party = party(231, "1.0.0").await;
    let owner = &party.owner;
    let list = offered(owner).await;
    assert!(list.plugins.is_empty());
    assert_eq!(list.included("org.example.other"), None);
    let file = list.included(MUSIC).expect("it is offered");
    assert_eq!((&file.name[..], &file.version[..]), ("Musik", "1.0.0"));
    assert_eq!((file.is_update(), &file.path), (false, &None));
    assert!(file.abilities.iter().all(|ability| !ability.approved));

    let steps = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&steps);
    let on_step = move |step| heard.lock().expect("the steps").push(step);
    soon(owner.add_plugin(&file, on_step)).await.expect("added");
    let steps = steps.lock().expect("the steps").clone();
    assert_eq!(steps, [AddStep::Checking, AddStep::Approving]);

    let list = soon(owner.list_plugins("de")).await.expect("a list");
    assert!(list.included.is_empty(), "nothing is left to add");
    let info = &list.plugins[0].info;
    assert_eq!((&info.id[..], info.state()), (MUSIC, PluginState::Off));
    assert!(!info.enabled);
    assert!(info.abilities.iter().all(|ability| ability.approved));
    // The answer may have been lost: the same once more changes nothing.
    assert_eq!(soon(owner.add_plugin(&file, |_| ())).await, Ok(()));
    party.server.shutdown().await;
}

/// Most servers come with none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_comes_with_nothing_offers_nothing() {
    let party = Party::new(234).await;
    let list = soon(party.owner.list_plugins("en")).await.expect("a list");
    assert!(list.included.is_empty());
    assert_eq!(list.included(MUSIC), None);
    party.server.shutdown().await;
}

/// An update is one for what the party has, and for nothing it got meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_takes_the_place_of_what_the_person_was_told_of() {
    let party = party(232, "1.2.0").await;
    let owner = &party.owner;
    let new = offered(owner).await.included(MUSIC).expect("offered");
    let first = party.shown(&quiet("1.0.0"), "en").await;
    soon(owner.add_plugin(&first, |_| ())).await.expect("added");
    let added = soon(owner.add_plugin(&new, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::PartyChanged));

    let update = offered(owner).await.included(MUSIC).expect("offered");
    assert!(update.is_update());
    assert!(update.abilities.iter().all(|ability| ability.approved));
    let before = update.installed.as_ref().expect("what the party has");
    assert_eq!(before.version, "1.0.0");
    soon(owner.add_plugin(&update, |_| ()))
        .await
        .expect("added");
    let list = soon(owner.list_plugins("en")).await.expect("a list");
    assert_eq!(list.plugins[0].info.version, "1.2.0");
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_is_another_by_now_is_not_added() {
    let party = party(233, "1.0.0").await;
    let file = offered(&party.owner).await.included(MUSIC);
    let file = file.expect("it is offered");
    let path = party.server.included_file(0);
    std::fs::write(path, quiet("6.6.6").pack()).expect("written");
    for _ in 0..2 {
        // The second time the server does not offer it any more.
        let added = soon(party.owner.add_plugin(&file, |_| ())).await;
        assert_eq!(added, Err(AddPluginError::FileChanged));
    }
    let list = soon(party.owner.list_plugins("en")).await.expect("a list");
    assert!(list.plugins.is_empty() && list.included.is_empty());
    party.server.shutdown().await;
}

const HASH: [u8; 64] = [7; 64];

/// A server of the test, and one that is added to it.
struct Scripted {
    server: TestServer,
    client: Client,
    handle: SessionHandle,
    peer: Peer,
    file: PluginFile,
}

/// What the party has: nothing, or the plugin with this hash.
fn has(sha512: Option<[u8; 64]>) -> PluginListing {
    let plugins = sha512.map(|sha512| ListedPlugin {
        info: v2::PluginInfo {
            id: MUSIC.to_owned(),
            version: "1.0.0".to_owned(),
            sha512: Bytes::copy_from_slice(&sha512),
            ..v2::PluginInfo::default()
        },
        settings: Vec::new(),
    });
    PluginListing {
        plugins: plugins.into_iter().collect(),
        ..PluginListing::default()
    }
}

impl Scripted {
    async fn new(installed: Option<[u8; 64]>) -> Self {
        Self::with_config(installed, config()).await
    }

    async fn with_config(installed: Option<[u8; 64]>, config: EngineConfig) -> Self {
        let mut server = TestServer::start(1, snapshot("Night Shift"));
        let client = Client::with_config(9, config);
        let session = client.join(&server).await;
        let peer = server.peer().await;
        let handle = client.engine.session(session).expect("the session");
        let file = PluginFile {
            id: MUSIC.to_owned(),
            name: "Music".to_owned(),
            version: "1.0.0".to_owned(),
            publisher: "The tests".to_owned(),
            abilities: Vec::new(),
            installed: installed.map(|sha512| InstalledPlugin {
                version: "1.0.0".to_owned(),
                sha512: sha512.to_vec(),
                was_approved: false,
                approved: [].into(),
            }),
            path: None,
            sha512: HASH,
            size: 1,
        };
        Self {
            server,
            client,
            handle,
            peer,
            file,
        }
    }

    fn add(&self) -> tokio::task::JoinHandle<Result<(), AddPluginError>> {
        let (handle, file) = (self.handle.clone(), self.file.clone());
        tokio::spawn(async move { handle.add_plugin(&file, |_| ()).await })
    }

    /// The engine asks for the list, and the party has this.
    async fn lists(&mut self, sha512: Option<[u8; 64]>) {
        self.answers_the_list(has(sha512)).await;
    }

    async fn answers_the_list(&mut self, listing: PluginListing) {
        let mut stream = self.peer.bulk().await;
        let listing = Payload::ListPlugins(page(listing));
        let frames = bulk::split(stream.request.request_id, listing).expect("splits");
        stream.send(&frames).await;
        stream.finish();
    }

    /// The next request, which is the one that installs it.
    async fn asked(&mut self) -> (u32, v2::InstallIncludedPlugin) {
        let frame = self.peer.request().await;
        match frame.body {
            Some(Body::InstallIncludedPlugin(asked)) => (frame.request_id, asked),
            other => panic!("not what installs it: {other:?}"),
        }
    }

    /// The next request, which announces the file.
    async fn announced(&mut self) -> u32 {
        let frame = self.peer.request().await;
        let is_it = matches!(frame.body, Some(Body::InstallPlugin(_)));
        assert!(is_it, "{:?}", frame.body);
        frame.request_id
    }

    /// The next request, which approves it.
    async fn approves(&mut self) {
        let frame = self.peer.request().await;
        let Some(Body::ApprovePlugin(approval)) = frame.body else {
            panic!("no approval: {:?}", frame.body);
        };
        assert_eq!(approval.sha512[..], HASH);
        self.peer.ok(frame.request_id, None).await;
    }
}

fn conflict(conflict: i32) -> Status {
    Status {
        code: StatusCode::Conflict.into(),
        plugin_conflict: conflict,
        message: "why".to_owned(),
        ..Status::default()
    }
}

/// The server hears what the person was shown: of the party and of the package.
/// While it has another on its way it is asked again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_that_has_to_wait_for_its_turn_is_asked_for_again() {
    let mut s = Scripted::new(Some([1; 64])).await;
    let adding = s.add();
    s.lists(Some([1; 64])).await;
    for _ in 0..3 {
        let (id, asked) = s.asked().await;
        assert_eq!(asked.plugin_id, MUSIC);
        assert_eq!(asked.sha512[..], HASH);
        assert_eq!(asked.installed_sha512[..], [1; 64]);
        let status = conflict(PluginConflict::AnotherOnItsWay.into());
        s.peer.status(id, status).await;
    }
    let (id, _) = s.asked().await;
    s.peer.ok(id, None).await;
    s.approves().await;
    assert_eq!(soon(adding).await.expect("no panic"), Ok(()));
    s.server.shutdown().await;
}

/// It is not waited for without an end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_that_never_has_its_turn_says_so() {
    let mut s = Scripted::new(None).await;
    let adding = s.add();
    s.lists(None).await;
    let answers = async {
        loop {
            let (id, _) = s.asked().await;
            let status = conflict(PluginConflict::AnotherOnItsWay.into());
            s.peer.status(id, status).await;
        }
    };
    let ended = tokio::select! {
        ended = soon(adding) => ended.expect("no panic"),
        () = answers => unreachable!("it never ends"),
    };
    assert_eq!(ended, Err(AddPluginError::AnotherOnItsWay));
}

/// Nobody is told a cause that is not the cause, and nothing says that waiting
/// would help.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reason_of_a_newer_server_is_not_taken_for_another_package_on_its_way() {
    for unknown in [PluginConflict::Unspecified.into(), 99] {
        let mut s = Scripted::new(None).await;
        let adding = s.add();
        s.lists(None).await;
        let (id, _) = s.asked().await;
        s.peer.status(id, conflict(unknown)).await;
        nothing_was_asked(&mut s).await;
        let ended = soon(adding).await.expect("no panic");
        let Err(AddPluginError::Failed(TransferError::Refused(refusal))) = ended else {
            panic!("not what the server said: {ended:?}");
        };
        assert_eq!(refusal.server_message(), "why");
    }
}

/// A server that gives no reason has another package on its way. One that gives
/// a reason nobody here knows is not such a server.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_waits_for_its_turn_and_not_for_a_reason_of_a_newer_server() {
    let files = TempDir::new("newer-reason");
    let path = files.file("plugin.pplug");
    std::fs::write(&path, b"1").expect("written");
    let mut s = Scripted::new(None).await;
    s.file.path = Some(path);
    let adding = s.add();
    let id = s.announced().await;
    s.peer.status(id, conflict(0)).await;
    let id = s.announced().await;
    s.peer.status(id, conflict(99)).await;
    nothing_was_asked(&mut s).await;
    let ended = soon(adding).await.expect("no panic");
    let Err(AddPluginError::Failed(TransferError::Refused(refusal))) = ended else {
        panic!("not what the server said: {ended:?}");
    };
    assert_eq!(refusal.server_message(), "why");
}

/// The disk of the server may need long for it, and no other request gets that
/// time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_server_may_take_longer_to_install_one_than_to_answer_another_request() {
    let quick = Duration::from_secs(1);
    let mut s = Scripted::with_config(
        None,
        EngineConfig {
            request_timeout: quick,
            included_install_timeout: 5 * quick,
            ..config()
        },
    )
    .await;
    let adding = s.add();
    s.lists(None).await;
    let (id, _) = s.asked().await;
    let other = v2::EnablePlugin {
        plugin_id: MUSIC.to_owned(),
        enabled: false,
    };
    // It is asked later and given up first.
    let other = soon(s.handle.request(other)).await;
    assert_eq!(other, Err(RequestError::TimedOut));
    assert!(!adding.is_finished(), "its time is not over");
    s.peer.request().await;
    s.peer.ok(id, None).await;
    s.approves().await;
    assert_eq!(soon(adding).await.expect("no panic"), Ok(()));

    let adding = s.add();
    s.lists(None).await;
    s.asked().await;
    let ended = soon(adding).await.expect("no panic");
    let timed_out = AddPluginError::Failed(TransferError::TimedOut);
    assert_eq!(ended, Err(timed_out), "and it has an end");
}

/// Whoever shows the list can say that more may come.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_says_that_the_server_still_reads_what_it_comes_with() {
    let mut s = Scripted::new(None).await;
    for is_reading_included in [true, false] {
        let handle = s.handle.clone();
        let list = tokio::spawn(async move { handle.list_plugins("en").await });
        s.answers_the_list(PluginListing {
            is_reading_included,
            ..PluginListing::default()
        })
        .await;
        let list = soon(list).await.expect("no panic").expect("a list");
        assert_eq!(list.is_reading_included, is_reading_included);
    }
}

/// Somebody changed the party between the list and the request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_party_got_meanwhile_decides() {
    for (now, expected) in [
        (Some(HASH), Ok(())),
        (Some([3; 64]), Err(AddPluginError::PartyChanged)),
    ] {
        let mut s = Scripted::new(None).await;
        let adding = s.add();
        s.lists(None).await;
        let (id, _) = s.asked().await;
        let status = conflict(PluginConflict::PartyChanged.into());
        s.peer.status(id, status).await;
        s.lists(now).await;
        if expected.is_ok() {
            s.approves().await;
        }
        assert_eq!(soon(adding).await.expect("no panic"), expected);
    }
}

/// Nothing is asked of the server for a party that is not the one it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_party_that_changed_is_left_alone() {
    let mut s = Scripted::new(None).await;
    let adding = s.add();
    s.lists(Some([3; 64])).await;
    let ended = soon(adding).await.expect("no panic");
    assert_eq!(ended, Err(AddPluginError::PartyChanged));
    nothing_was_asked(&mut s).await;
}

/// The next request the server hears is another one.
async fn nothing_was_asked(s: &mut Scripted) {
    let other = v2::EnablePlugin {
        plugin_id: MUSIC.to_owned(),
        enabled: false,
    };
    let (answer, ()) = tokio::join!(s.handle.request(other), async {
        let frame = s.peer.request().await;
        let is_other = matches!(frame.body, Some(Body::EnablePlugin(_)));
        assert!(is_other, "{:?}", frame.body);
        s.peer.ok(frame.request_id, None).await;
    });
    assert_eq!(answer, Ok(()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_nobody_waits_for_any_more_asks_for_nothing() {
    let mut s = Scripted::new(None).await;
    let adding = s.add();
    let mut stream = s.peer.bulk().await;
    adding.abort();
    assert!(adding.await.expect_err("stopped").is_cancelled());
    let id = stream.request.request_id;
    let listing = Payload::ListPlugins(page(has(None)));
    stream
        .send(&bulk::split(id, listing).expect("splits"))
        .await;
    stream.finish();
    nothing_was_asked(&mut s).await;
}

/// The connection goes before the answer comes. Whoever tries again finds it
/// there, and only what is missing is done.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_that_is_lost_ends_the_call_and_the_next_one_goes_on_from_there() {
    let mut s = Scripted::new(None).await;
    let adding = s.add();
    s.lists(None).await;
    s.asked().await;
    s.peer.close(CloseCode::ServerShutdown);
    let ended = soon(adding).await.expect("no panic");
    assert_eq!(ended, Err(AddPluginError::Disconnected));

    s.peer = s.server.peer().await;
    let again = s.peer.session_id;
    let mut reader = s.client.reader(s.handle.id());
    wait_for(&mut reader, |state| {
        state.connection.is_connected() && state.server_session_id == again
    })
    .await;
    let adding = s.add();
    s.lists(Some(HASH)).await;
    s.approves().await;
    assert_eq!(soon(adding).await.expect("no panic"), Ok(()));
}
