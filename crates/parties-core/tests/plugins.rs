//! The requests about plugins, and a package on its way to the real server
//! (`docs/architecture/21-plugins.md` sections 6 and 8).

#[path = "support/playing.rs"]
mod playing;
mod support;

use core::time::Duration;

use parties_core::{
    AddPluginError, AddStep, RequestError, ServerRef, SessionHandle, TransferError,
};
use parties_identity::{Host, JoinLink};
use parties_proto::bytes::Bytes;
use parties_proto::plugins::listed;
use parties_proto::v2::{self, PluginState};
use parties_testkit::{ImpairedRelay, LinkImpairment, TestPlugin};
use playing::{MUSIC, plays_in, sign_in};
use sha2::{Digest as _, Sha512};
use support::real::{RealServer, TempDir};
use support::{Client, soon, wait_for};

fn music(version: &str) -> Bytes {
    TestPlugin::new(MUSIC, version).pack().into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_installed_and_listed_and_a_refusal_says_why() {
    let server = RealServer::start(201);
    let client = Client::new(21);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = sign_in(&client, link.clone().with_join_code(server.owner_code())).await;
    let list = || async {
        let page = soon(owner.fetch(v2::ListPlugins::default()))
            .await
            .expect("a list");
        let listing = listed(page).expect("a list within the limits");
        let plugins = listing.plugins.into_iter().map(|plugin| plugin.info);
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
    let Err(TransferError::Refused(RequestError::RefusedPackage { fault, message })) = refused
    else {
        panic!("this is no package: {refused:?}");
    };
    assert_eq!(fault, v2::PluginPackageFault::NoPackage);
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_without_a_connection_is_not_waited_for() {
    let server = RealServer::start(219);
    let client = Client::new(219);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
    let files = TempDir::new("offline-plugin");
    let path = files.file("plugin.pplug");
    std::fs::write(&path, music("1.0.0")).expect("written");
    let file = soon(owner.read_plugin(path, "en")).await.expect("a plugin");
    assert!(soon(client.engine.disconnect(owner.id())).await);
    let added = soon(owner.add_plugin(&file, |_| ())).await;
    assert_eq!(added, Err(AddPluginError::Disconnected));
    server.shutdown().await;
}

/// An owner whose way to the server carries a megabyte a second, and a
/// package that takes some seconds on it.
struct SlowOwner {
    server: RealServer,
    client: Client,
    owner: SessionHandle,
    package: Bytes,
    relay: ImpairedRelay,
}

impl SlowOwner {
    async fn new(seed: u8) -> Self {
        Self::with_weight(seed, 2 << 20).await
    }

    /// With a package of so many bytes and more.
    async fn with_weight(seed: u8, weight: usize) -> Self {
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
                .with_weight(weight)
                .pack()
                .into(),
            relay,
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
    let page = soon(slow.owner.fetch(v2::ListPlugins::default())).await;
    let listing = listed(page.expect("a list")).expect("a list within the limits");
    assert!(listing.plugins.is_empty(), "{listing:?}");

    // The next one is in nobody's way.
    let id = soon(slow.owner.install_plugin(music("1.0.0"))).await;
    assert_eq!(id.expect("installed"), MUSIC);
    slow.server.shutdown().await;
}

/// The page says how much went, and stops it when the person does. The next
/// file goes at once, though the server hears of the end of the first on another
/// stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_on_its_way_says_how_far_it_is_and_can_be_stopped() {
    // Much longer on its way than the other one waits for its turn.
    let slow = SlowOwner::with_weight(206, 12 << 20).await;
    let files = TempDir::new("slow-plugin");
    let read = async |name: &str, package: &[u8]| {
        let path = files.file(name);
        std::fs::write(&path, package).expect("written");
        soon(slow.owner.read_plugin(path, "en")).await
    };
    let large = read("large.pplug", &slow.package).await.expect("a plugin");
    let small = read("small.pplug", &music("1.0.0"))
        .await
        .expect("a plugin");
    let size = slow.package.len() as u64;
    let (on_step, mut steps) = tokio::sync::mpsc::unbounded_channel();
    let some_of_it = async {
        let mut before = 0;
        loop {
            match steps.recv().await.expect("a step") {
                AddStep::Sending { sent, of } => {
                    assert_eq!(of, size);
                    assert!(before <= sent && sent < of);
                    before = sent;
                }
                step => panic!("too fast: {step:?}"),
            }
            if before > 0 && slow.arrived().is_some() {
                break;
            }
        }
        // While it is on its way there is no place for another.
        let other = slow.owner.add_plugin(&small, |_| ()).await;
        assert_eq!(other, Err(AddPluginError::AnotherOnItsWay));
    };
    tokio::select! {
        end = slow.owner.add_plugin(&large, |step| on_step.send(step).expect("heard")) => {
            panic!("too fast: {end:?}")
        }
        () = soon(some_of_it) => {}
    }
    soon(slow.owner.add_plugin(&small, |_| ()))
        .await
        .expect("added");
    let list = soon(slow.owner.list_plugins("en")).await.expect("a list");
    let hash = Sha512::digest(music("1.0.0"));
    assert_eq!(list.plugins[0].info.sha512[..], hash[..]);
    slow.server.shutdown().await;
}

/// A package waits a moment for another one to end. What that one leaves behind
/// is not what the person was asked about.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_arrived_while_a_file_waited_for_its_turn_is_not_replaced() {
    let slow = SlowOwner::new(209).await;
    let files = TempDir::new("turn-plugin");
    let path = files.file("plugin.pplug");
    std::fs::write(&path, music("0.9.0")).expect("written");
    let file = soon(slow.owner.read_plugin(path, "en")).await;
    let file = file.expect("a plugin");
    let (owner, package) = (slow.owner.clone(), slow.package.clone());
    let first = tokio::spawn(async move { owner.install_plugin(package).await });
    slow.half_way().await;
    let end = soon(async {
        loop {
            match slow.owner.add_plugin(&file, |_| ()).await {
                // It takes longer than a file waits for its turn.
                Err(AddPluginError::AnotherOnItsWay) => {}
                end => return end,
            }
        }
    });
    assert_eq!(end.await, Err(AddPluginError::PartyChanged));
    soon(first).await.expect("no panic").expect("installed");
    let list = soon(slow.owner.list_plugins("en")).await.expect("a list");
    assert_eq!(list.plugins[0].info.version, "1.0.0");
    slow.server.shutdown().await;
}

/// Another window of the owner announces its packages all the time, much faster
/// than a file gets from its announcement to its sending: one of them takes its
/// place. That is another package on its way, and not one that is not there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_whose_place_was_taken_says_that_another_is_on_its_way() {
    let slow = SlowOwner::new(223).await;
    let files = TempDir::new("displaced-plugin");
    let path = files.file("plugin.pplug");
    std::fs::write(&path, music("1.0.0")).expect("written");
    let file = soon(slow.owner.read_plugin(path, "en")).await;
    let file = file.expect("a plugin");
    let code = soon(slow.owner.request(v2::CreateJoinCode::default())).await;
    let code = support::real::secret(&code.expect("a join code").code);
    let link = ServerRef::link(&slow.server.link(None)).expect("a link");
    let window = Client::new(223);
    let other = sign_in(&window, link.with_join_code(code)).await;
    let announces = async {
        loop {
            let announced = v2::InstallPlugin {
                size: 1,
                sha512: Sha512::digest(b"another").to_vec().into(),
            };
            other.request(announced).await.expect("there is a place");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let far = LinkImpairment::impair(0.0, 100, 0, 0.0);
    slow.relay.set_uplink(far);
    let end = tokio::select! {
        end = soon(slow.owner.add_plugin(&file, |_| ())) => end,
        () = announces => unreachable!("it does not end"),
    };
    assert_eq!(end, Err(AddPluginError::AnotherOnItsWay));
    let list = soon(other.list_plugins("en")).await.expect("a list");
    assert!(list.plugins.is_empty());
    slow.server.shutdown().await;
}

/// The caller hears of it at once, whichever side ended the connection, and
/// whichever call it made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_is_lost_half_way_ends_the_call() {
    let cases = [
        (204, true, true),
        (205, true, false),
        (207, false, true),
        (208, false, false),
    ];
    for (seed, by_server, from_a_file) in cases {
        let slow = SlowOwner::new(seed).await;
        let owner = slow.owner.clone();
        let package = slow.package.clone();
        let files = TempDir::new("lost-plugin");
        let path = files.file("plugin.pplug");
        std::fs::write(&path, &package).expect("written");
        let file = soon(owner.read_plugin(path, "en")).await.expect("a plugin");
        let call = tokio::spawn(async move {
            if from_a_file {
                let end = owner.add_plugin(&file, |_| ()).await;
                end == Err(AddPluginError::Disconnected)
            } else {
                let end = owner.install_plugin(package).await;
                matches!(end, Err(TransferError::Disconnected))
            }
        });
        slow.half_way().await;
        if by_server {
            slow.server.shutdown().await;
        } else {
            assert!(soon(slow.client.engine.disconnect(slow.owner.id())).await);
        }
        let is_said = soon(call).await.expect("the call ends");
        assert!(is_said, "by the server: {by_server}, {from_a_file}");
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
