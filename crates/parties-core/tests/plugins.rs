//! The requests about plugins, and a package on its way to the real server
//! (`docs/architecture/21-plugins.md` sections 6 and 8).

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;
mod support;

use core::time::Duration;

use parties_core::{Connect, RequestError, ServerRef, SessionHandle, SessionReader, TransferError};
use parties_identity::{Host, JoinLink};
use parties_proto::bytes::Bytes;
use parties_proto::plugins::listed;
use parties_proto::v2::{self, PluginState};
use parties_testkit::{ImpairedRelay, LinkImpairment, TestPlugin};
use support::real::RealServer;
use support::{Client, soon, wait_for};

const MUSIC: &str = "org.example.music";

fn music(version: &str) -> Bytes {
    TestPlugin::new(MUSIC, version).pack().into()
}

async fn sign_in(client: &Client, reference: ServerRef) -> SessionHandle {
    let connected = soon(client.engine.connect(reference)).await;
    let Connect::Connected(session) = connected.expect("the server admits it") else {
        panic!("a link vouches for the key");
    };
    client.engine.session(session).expect("the session")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_installed_and_listed_and_a_refusal_says_why() {
    let server = RealServer::start(201);
    let client = Client::new(21);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = sign_in(&client, link.clone().with_join_code(server.owner_code())).await;
    let list = || async {
        let page = soon(owner.fetch(v2::ListPlugins {})).await.expect("a list");
        let plugins = listed(page).expect("a list within the limits");
        let plugins = plugins.into_iter().map(|plugin| plugin.info);
        plugins
            .map(|info| (info.id.clone(), info.version.clone(), info.state()))
            .collect::<Vec<_>>()
    };

    for version in ["1.0.0", "1.1.0"] {
        let id = soon(owner.install_plugin(music(version))).await;
        assert_eq!(id.expect("installed"), MUSIC);
        let installed = (MUSIC.to_owned(), version.to_owned(), PluginState::Off);
        assert_eq!(list().await, [installed]);
    }

    // What is wrong with a package comes at the end of its way.
    let refused = soon(owner.install_plugin(Bytes::from_static(b"no package"))).await;
    let Err(TransferError::Refused(RequestError::Invalid { message })) = refused else {
        panic!("this is no package: {refused:?}");
    };
    assert!(!message.is_empty());
    assert_eq!(list().await.len(), 1);

    // Who may not install is told so before anything is sent.
    let created = soon(owner.request(v2::CreateJoinCode::default())).await;
    let code = support::real::secret(&created.expect("a join code").code);
    let guest_client = Client::new(22);
    let guest = sign_in(&guest_client, link.with_join_code(code)).await;
    let refused = soon(guest.install_plugin(music("2.0.0"))).await;
    assert!(matches!(
        refused,
        Err(TransferError::Refused(
            RequestError::PermissionDenied { .. }
        ))
    ));

    let remove = v2::RemovePlugin {
        plugin_id: MUSIC.to_owned(),
        keep_files: false,
    };
    soon(owner.request(remove)).await.expect("removed");
    assert!(list().await.is_empty());
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_without_a_connection_is_not_waited_for() {
    let server = RealServer::start(202);
    let client = Client::new(23);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
    let left = soon(client.engine.disconnect(owner.id())).await;
    assert!(left);
    let refused = soon(owner.install_plugin(music("1.0.0"))).await;
    assert!(
        matches!(refused, Err(TransferError::Disconnected)),
        "{refused:?}"
    );
}

/// An owner whose way to the server carries a megabyte a second, and a
/// package that takes some seconds on it.
struct SlowOwner {
    server: RealServer,
    client: Client,
    owner: SessionHandle,
    package: Bytes,
    _relay: ImpairedRelay,
}

impl SlowOwner {
    async fn new(seed: u8) -> Self {
        let server = RealServer::start(seed);
        let relay = ImpairedRelay::start(server.address, 5).expect("a relay on loopback");
        relay.set_uplink(LinkImpairment::impair(0.0, 0, 0, 8_000_000.0));
        let front = relay.front_addr();
        let host = Host::from_ip(front.ip()).expect("an address of one host");
        let code = Some(server.owner_code());
        let link = JoinLink::new(host, front.port(), code, server.key.public_key());
        let link = ServerRef::link(&link.expect("a port above zero")).expect("a link");
        let client = Client::new(seed);
        Self {
            owner: sign_in(&client, link).await,
            server,
            client,
            package: TestPlugin::new(MUSIC, "1.0.0")
                .with_weight(2 << 20)
                .pack()
                .into(),
            _relay: relay,
        }
    }

    /// How much of a package on its way the server holds; `None` when it has
    /// none.
    fn arrived(&self) -> Option<u64> {
        let on_the_way = std::fs::read_dir(self.server.plugins_dir().join("incoming"));
        let mut files = on_the_way.expect("the folder").flatten();
        // Asked of the file: its folder may only know once it is closed.
        let file = std::fs::metadata(files.next()?.path());
        file.ok().map(|file| file.len())
    }

    /// Waits until the server has a part of the package, and not all of it.
    async fn half_way(&self) {
        let arrived = async {
            loop {
                match self.arrived() {
                    Some(arrived) if arrived > 0 => return arrived,
                    _ => tokio::time::sleep(Duration::from_millis(5)).await,
                }
            }
        };
        assert!(soon(arrived).await < self.package.len() as u64);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_nobody_waits_for_any_more_is_not_sent_to_its_end() {
    let slow = SlowOwner::new(203).await;
    tokio::select! {
        end = slow.owner.install_plugin(slow.package.clone()) => panic!("too fast: {end:?}"),
        () = slow.half_way() => {}
    }
    soon(async {
        while slow.arrived().is_some() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    // It is gone because it was thrown away, and not because it arrived.
    let page = soon(slow.owner.fetch(v2::ListPlugins {})).await;
    let plugins = listed(page.expect("a list")).expect("a list within the limits");
    assert!(plugins.is_empty(), "{plugins:?}");

    // The next one is in nobody's way.
    let id = soon(slow.owner.install_plugin(music("1.0.0"))).await;
    assert_eq!(id.expect("installed"), MUSIC);
    slow.server.shutdown().await;
}

/// The caller hears of it at once, whichever side ended the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_is_lost_half_way_ends_the_call() {
    for (seed, by_server) in [(204, true), (205, false)] {
        let slow = SlowOwner::new(seed).await;
        let owner = slow.owner.clone();
        let package = slow.package.clone();
        let call = tokio::spawn(async move { owner.install_plugin(package).await });
        slow.half_way().await;
        if by_server {
            slow.server.shutdown().await;
        } else {
            assert!(soon(slow.client.engine.disconnect(slow.owner.id())).await);
        }
        let end = soon(call).await.expect("the call ends");
        assert!(
            matches!(end, Err(TransferError::Disconnected)),
            "by the server: {by_server}, {end:?}"
        );
    }
}

/// Turns the plugin of the tests on in a channel, and waits until it runs.
async fn plays_in(owner: &SessionHandle, reader: &mut SessionReader, channel: u64) {
    let settings = "[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n\
                    [[command]]\nname = \"obey\"\nsummary = \"label\"\n";
    let plugin = TestPlugin::new(MUSIC, "1.0.0")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(settings)
        .with_server(guest::escape());
    let installed = soon(owner.install_plugin(plugin.pack().into())).await;
    installed.expect("installed");
    let plugin_id = MUSIC.to_owned();
    let approve = v2::ApprovePlugin {
        plugin_id: plugin_id.clone(),
        version: "1.0.0".to_owned(),
        capabilities: ["voice-play", "voice-listen", "chat-post", "commands"]
            .map(str::to_owned)
            .into(),
    };
    soon(owner.request(approve)).await.expect("approved");
    let on = v2::SetPluginChannels {
        plugin_id: plugin_id.clone(),
        channel_ids: vec![channel],
    };
    soon(owner.request(on)).await.expect("on there");
    let enabled = true;
    let enable = v2::EnablePlugin { plugin_id, enabled };
    soon(owner.request(enable)).await.expect("on");
    // The server compiles it.
    let begin = std::time::Instant::now();
    while !reader.snapshot().plugins.running.contains_key(MUSIC) {
        assert!(begin.elapsed() < Duration::from_secs(60), "it never runs");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Without a window: what a program that uses the engine has of a plugin.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_activity_and_the_answer_to_a_command_reach_the_state_of_the_session() {
    let server = RealServer::start(205);
    let client = Client::new(25);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
    let mut reader = client.reader(owner.id());
    let state = reader.snapshot();
    assert!(state.plugins.offered && state.plugins.running.is_empty());
    let channel = state.channels_of(v2::ChannelKind::Text)[0].id;
    plays_in(&owner, &mut reader, channel).await;
    let commands = &reader.snapshot().plugins.running[MUSIC].commands;
    assert_eq!(*commands, ["obey"]);

    let start = v2::StartActivity {
        plugin_id: MUSIC.to_owned(),
        channel_id: channel,
    };
    let started = soon(owner.request(start.clone())).await.expect("it starts");
    let id = started.activity_id;
    wait_for(&mut reader, |state| state.plugins.activities.contains(id)).await;
    let again = soon(owner.request(start)).await;
    assert!(
        matches!(again, Err(RequestError::Conflict { .. })),
        "{again:?}"
    );

    let order = v2::RunCommand {
        plugin_id: MUSIC.to_owned(),
        channel_id: channel,
        name: "obey".to_owned(),
        arguments: format!("party status {id} a-song"),
    };
    let done = soon(owner.request(order)).await.expect("it answers");
    assert_eq!(done.outcome(), v2::PluginCommandOutcome::Answered);
    let said = done.text.and_then(|text| text.kind);
    let ok = v2::plugin_text::Kind::Plain("ok".to_owned());
    assert_eq!(said, Some(ok));
    wait_for(&mut reader, |state| {
        let activity = state.plugins.activities.get(id);
        activity.is_some_and(|activity| activity.status.is_some())
    })
    .await;

    let end = v2::EndActivity { activity_id: id };
    soon(owner.request(end)).await.expect("it ends");
    wait_for(&mut reader, |state| state.plugins.activities.is_empty()).await;
    server.shutdown().await;
}
