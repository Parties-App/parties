//! The parts of a plugin from the real server
//! (`docs/architecture/21-plugins.md` section 7): fetched once, checked, kept,
//! and found there the next time.

#[path = "support/playing.rs"]
mod playing;
mod support;

use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parties_core::{
    Connect, EngineConfig, PartError, PartRequest, PluginAssets, PluginCode, ServerRef,
    SessionHandle,
};
use parties_identity::{Host, JoinLink};
use parties_plugin_api::Package;
use parties_proto::v2::{self, ChannelKind};
use parties_testkit::{ImpairedRelay, LinkImpairment, TestPlugin};
use playing::*;
use support::real::{RealServer, TempDir, secret};
use support::{Client, config, soon, wait_for};

/// A server on which the plugin runs, and its owner.
struct Party {
    server: RealServer,
    owner: SessionHandle,
    channel: u64,
    /// What was started before anybody asked for a part.
    before: u64,
    _client: Client,
}

/// The plugin with a face, a picture, a text of a page and code.
fn plugin(version: &str, picture: u64) -> TestPlugin {
    that_obeys(version, "")
        .with_picture("cards/ace.png", 300_000, picture)
        .with_client()
}

impl Party {
    async fn with(seed: u8, plugin: &TestPlugin) -> Self {
        let server = RealServer::start(seed);
        let client = Client::new(seed);
        let link = ServerRef::link(&server.link(None)).expect("a link");
        let owner = sign_in(&client, link.with_join_code(server.owner_code())).await;
        let channel = owner.state().channels_of(ChannelKind::Text)[0].id;
        let mut party = Self {
            server,
            owner,
            channel,
            before: 0,
            _client: client,
        };
        party.installs(plugin).await;
        turns_on(&party.owner, &mut party.owner.reader(), channel).await;
        has_face(&party.owner, "1.0.0").await;
        party.before = party.started();
        party
    }

    async fn installs(&self, plugin: &TestPlugin) {
        // The server checks and writes all of it before it answers.
        let installed = self.owner.install_plugin(plugin.pack().into());
        let installed = tokio::time::timeout(RUNS_WITHIN, installed).await;
        installed.expect("it answers").expect("installed");
    }

    /// The file streams the server has served since it started.
    fn started(&self) -> u64 {
        let text = self.server.server.metrics_text();
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix("parties_transfers_total{result=\"started\"}"));
        line.expect("the metric").trim().parse().expect("a count")
    }

    /// How many more there are since this was called the last time.
    fn fetched(&mut self) -> u64 {
        let started = self.started();
        started - core::mem::replace(&mut self.before, started)
    }

    async fn code(&self) -> parties_identity::JoinCode {
        let created = soon(self.owner.request(v2::CreateJoinCode::default())).await;
        secret(&created.expect("a join code").code)
    }

    /// Signs the client in as a new member.
    async fn admits(&self, client: &Client) -> SessionHandle {
        let link = ServerRef::link(&self.server.link(None)).expect("a link");
        sign_in(client, link.with_join_code(self.code().await)).await
    }

    /// Signs in a client that was a member before.
    async fn returns(&self, client: &Client) -> SessionHandle {
        let link = ServerRef::link(&self.server.link(None)).expect("a link");
        sign_in(client, link).await
    }
}

/// A client that keeps files in this folder.
fn keeping(seed: u8, folder: &Path) -> Client {
    let picture_cache = Some(folder.to_owned());
    Client::with_config(
        seed,
        EngineConfig {
            picture_cache,
            ..config()
        },
    )
}

/// Waits until the client has the face of this version.
async fn has_face(member: &SessionHandle, version: &str) {
    let mut reader = member.reader();
    let has_it = reader.wait_for(|state| {
        let plugin = state.plugins.running.get(MUSIC);
        let named = plugin.filter(|plugin| plugin.version == version);
        let named = named.and_then(|plugin| plugin.face.as_ref());
        let face = state.plugins.faces.get(MUSIC);
        face.zip(named)
            .is_some_and(|(face, named)| named.sha512 == face.sha512()[..])
    });
    let has_it = tokio::time::timeout(RUNS_WITHIN, has_it).await;
    has_it.expect("the face comes").expect("the session lives");
}

async fn asks_assets(member: &SessionHandle) -> PartRequest<PluginAssets> {
    soon(member.plugin_assets(MUSIC))
        .await
        .expect("it has some")
}

async fn asks_code(member: &SessionHandle) -> PartRequest<PluginCode> {
    soon(member.plugin_code(MUSIC)).await.expect("it has some")
}

async fn assets(member: &SessionHandle) -> Arc<PluginAssets> {
    soon(asks_assets(member).await.ready())
        .await
        .expect("they come")
}

async fn code(member: &SessionHandle) -> Arc<PluginCode> {
    soon(asks_code(member).await.ready())
        .await
        .expect("it comes")
}

/// What the client has is what the package holds.
async fn has_all(member: &SessionHandle, plugin: &TestPlugin, version: &str) {
    let package = Package::read(&plugin.pack()).expect("a package");
    let parts = package.parts();
    has_face(member, version).await;
    let state = member.state();
    let face = &state.plugins.faces[MUSIC];
    assert_eq!(face.sha512(), parts.face.sha512());
    assert_eq!(face.name("de"), "A plugin of the tests");
    assert_eq!(face.commands("en")[0].name, "obey");
    let part = parts.assets.as_ref().expect("a picture");
    let wanted = parties_plugin_api::Assets::read(part.bytes()).expect("assets");
    let has = assets(member).await;
    let has: Vec<_> = has
        .files
        .iter()
        .map(|(name, file)| (&name[..], &file[..]))
        .collect();
    let wanted: Vec<_> = wanted
        .files
        .iter()
        .map(|(name, file)| (&name[..], &file[..]))
        .collect();
    assert_eq!(has.len(), 1);
    assert!(has == wanted, "another picture");
    let part = parts.code.as_ref().expect("code");
    let wanted = parties_plugin_api::Code::read(part.bytes()).expect("code");
    let has = code(member).await;
    assert_eq!(
        (&has.component[..], &has.sha512),
        (&wanted.component[..], part.sha512())
    );
}

/// Waits until so many files are in the cache of the client.
async fn kept(client: &Client, files: usize) {
    let cache = client.engine.picture_cache();
    let mut usage = cache.watch().expect("it keeps files");
    let there = soon(usage.wait_for(|usage| usage.plugins.files == files)).await;
    there.expect("the engine runs");
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .flat_map(|entry| match entry.path() {
            path if path.is_dir() => files_in(&path),
            path => vec![path],
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_part_is_fetched_once_and_found_at_the_next_start() {
    let plugin = plugin("1.0.0", 1);
    let mut party = Party::with(221, &plugin).await;
    let (folder, other) = (TempDir::new("parts"), TempDir::new("parts"));
    let client = keeping(31, folder.path());
    let member = party.admits(&client).await;
    let second = keeping(32, other.path());
    let second_member = party.admits(&second).await;
    has_all(&member, &plugin, "1.0.0").await;
    has_all(&second_member, &plugin, "1.0.0").await;
    kept(&client, 3).await;
    kept(&second, 3).await;
    assert_eq!(party.fetched(), 6, "three parts for each of the two");
    has_all(&member, &plugin, "1.0.0").await;
    assert_eq!(party.fetched(), 0, "what is there is fetched again");

    // Nothing on the disk says which plugin it is of.
    for file in files_in(folder.path()) {
        let bytes = std::fs::read(&file).expect("the file");
        let holds = |text: &[u8]| bytes.windows(text.len()).any(|window| window == text);
        assert!(!holds(b"example") && !holds(b"tests"), "{file:?}");
        assert!(!file.to_string_lossy().contains("example"));
    }

    drop((member, client));
    let client = keeping(31, folder.path());
    let member = party.returns(&client).await;
    has_all(&member, &plugin, "1.0.0").await;
    assert_eq!(party.fetched(), 0, "the second start fetches");

    // One that was damaged meanwhile is, and only that.
    drop((member, client));
    let largest = files_in(folder.path())
        .into_iter()
        .max_by_key(|file| std::fs::metadata(file).expect("a file").len());
    let largest = largest.expect("three files");
    let mut bytes = std::fs::read(&largest).expect("the file");
    bytes[150_000] ^= 1;
    std::fs::write(&largest, &bytes).expect("written");
    let client = keeping(31, folder.path());
    let member = party.returns(&client).await;
    has_all(&member, &plugin, "1.0.0").await;
    assert_eq!(party.fetched(), 1);

    // "Clear" is of the disk: what is in use stays, and the rest comes anew.
    let cleared = soon(client.engine.picture_cache().clear()).await;
    assert_eq!(cleared.expect("it keeps files").files(), 0);
    has_all(&member, &plugin, "1.0.0").await;
    assert_eq!(party.fetched(), 2);

    // Whoever is removed keeps nothing of the party.
    let user_id = member.state().user_id;
    let kick = v2::KickMember { user_id };
    soon(party.owner.request(kick)).await.expect("kicked");
    kept(&client, 0).await;
    wait_for(&mut member.reader(), |state| state.plugins.faces.is_empty()).await;
    let refused = soon(member.plugin_code(MUSIC)).await;
    assert_eq!(refused.err(), Some(PartError::Ended));
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_without_a_folder_keeps_the_parts_in_memory() {
    keeps_in_memory(222, Client::new(33)).await;
}

/// As with a disk that is full: nothing can be written there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_whose_disk_takes_nothing_keeps_the_parts_in_memory() {
    let folder = TempDir::new("parts");
    let no_folder = folder.file("a file");
    std::fs::write(&no_folder, b"in the way").expect("written");
    let client = keeping(36, &no_folder);
    keeps_in_memory(227, client).await;
}

/// The parts are fetched once in a session, and with the next start again.
async fn keeps_in_memory(seed: u8, client: Client) {
    let plugin = plugin("1.0.0", 1);
    let mut party = Party::with(seed, &plugin).await;
    let member = party.admits(&client).await;
    has_face(&member, "1.0.0").await;
    party.fetched();
    let held = assets(&member).await;
    // Two who ask for the same have the same.
    assert!(Arc::ptr_eq(&held, &assets(&member).await));
    drop(held);
    assets(&member).await;
    code(&member).await;
    code(&member).await;
    assert_eq!(party.fetched(), 2);
    assert!(client.engine.held_part_bytes() > 300_000);

    let link = party.server.link(None);
    let session = member.id();
    soon(client.engine.disconnect(session)).await;
    wait_for(&mut member.reader(), |state| state.plugins.faces.is_empty()).await;
    assert_eq!(client.engine.held_part_bytes(), 0);
    let link = ServerRef::link(&link).expect("a link");
    let again = soon(client.engine.connect(link)).await.expect("admitted");
    let Connect::Connected(session) = again else {
        panic!("a link vouches for the key");
    };
    let member = client.engine.session(session).expect("the session");
    has_all(&member, &plugin, "1.0.0").await;
    assert_eq!(party.fetched(), 3, "something of the party stayed");

    // What the next version does not have goes from memory as well.
    assert!(client.engine.held_part_bytes() > 300_000);
    party.installs(&that_obeys("1.1.0", "").with_client()).await;
    has_face(&member, "1.1.0").await;
    assert!(client.engine.held_part_bytes() < 300_000);
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_fetches_the_parts_that_changed() {
    let mut party = Party::with(223, &plugin("1.0.0", 1)).await;
    let folder = TempDir::new("parts");
    let client = keeping(34, folder.path());
    let member = party.admits(&client).await;
    has_all(&member, &plugin("1.0.0", 1), "1.0.0").await;
    party.fetched();

    for (version, picture, parts) in [("1.1.0", 1, 1), ("1.2.0", 2, 2)] {
        // The version is in the face. The owner has it as well, before the
        // count begins.
        let next = plugin(version, picture);
        party.installs(&next).await;
        has_face(&party.owner, version).await;
        has_face(&member, version).await;
        // The package went to the server on one, and the owner has the face.
        assert_eq!(party.fetched(), 3);
        has_all(&member, &next, version).await;
        assert_eq!(party.fetched(), parts - 1, "{version}");
    }

    // The plugin is turned off, and the server then has none at all.
    enable(&party.owner, false).await;
    let mut reader = member.reader();
    wait_for(&mut reader, |state| state.plugins.faces.is_empty()).await;
    let refused = soon(member.plugin_code(MUSIC)).await;
    assert_eq!(refused.err(), Some(PartError::NoSuchPlugin));
    drop((member, client));
    let server = party.server.restarted(false).await;
    let client = keeping(34, folder.path());
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let member = sign_in(&client, link).await;
    let refused = soon(member.plugin_assets(MUSIC)).await;
    assert_eq!(refused.err(), Some(PartError::NotOffered));
    server.shutdown().await;
}

/// A picture so long, and a way from the server that carries so many bits of it
/// a second.
struct Way {
    picture: usize,
    rate: f64,
}

/// It takes more than a quarter of a minute, and the server installs it at once.
const LONG_WAY: Way = Way {
    picture: 2 << 20,
    rate: 1_000_000.0,
};

/// A member half way through assets that take long on their way.
struct HalfWay {
    party: Party,
    client: Client,
    member: SessionHandle,
    assets: PartRequest<PluginAssets>,
    _relay: ImpairedRelay,
}

impl HalfWay {
    async fn new(seed: u8, folder: &TempDir, way: Way) -> Self {
        let long = that_obeys("1.0.0", "").with_picture("long.png", way.picture, 1);
        let party = Party::with(seed, &long.with_client()).await;
        let relay = ImpairedRelay::start(party.server.address, 5).expect("a relay on loopback");
        relay.set_downlink(LinkImpairment::impair(0.0, 0, 0, way.rate));
        let front = relay.front_addr();
        let host = Host::from_ip(front.ip()).expect("an address of one host");
        let code = Some(party.code().await);
        let link = JoinLink::new(host, front.port(), code, party.server.key.public_key());
        let link = ServerRef::link(&link.expect("a port above zero")).expect("a link");
        let client = keeping(35, folder.path());
        let member = sign_in(&client, link).await;
        has_face(&member, "1.0.0").await;
        kept(&client, 1).await;
        let assets = asks_assets(&member).await;
        let begun = async {
            while assets.received() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        soon(begun).await;
        Self {
            party,
            client,
            member,
            assets,
            _relay: relay,
        }
    }

    /// Those who wait are told, and nothing of the part stays anywhere.
    async fn was_replaced(&mut self) {
        let outcome = soon(self.assets.ready()).await;
        assert_eq!(outcome.err(), Some(PartError::Replaced));
        assert!(self.assets.received() < self.assets.size());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_goes_in_the_middle_of_a_part_says_so_and_leaves_nothing() {
    let folder = TempDir::new("parts");
    let mut half = HalfWay::new(224, &folder, LONG_WAY).await;
    let remove = v2::RemovePlugin {
        plugin_id: MUSIC.to_owned(),
        keep_files: false,
    };
    soon(half.party.owner.request(remove))
        .await
        .expect("removed");
    half.was_replaced().await;
    // The face is all that is kept.
    kept(&half.client, 1).await;
    // Its streams are free: the next is fetched.
    let next = plugin("1.0.0", 1);
    half.party.installs(&next).await;
    let owner = &half.party.owner;
    turns_on(owner, &mut owner.reader(), half.party.channel).await;
    has_all(&half.member, &next, "1.0.0").await;
    half.party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_in_the_middle_of_a_part_says_so_and_the_next_is_fetched() {
    let folder = TempDir::new("parts");
    let mut half = HalfWay::new(225, &folder, LONG_WAY).await;
    let next = plugin("1.1.0", 1);
    half.party.installs(&next).await;
    half.was_replaced().await;
    has_all(&half.member, &next, "1.1.0").await;
    kept(&half.client, 4).await;
    half.party.server.shutdown().await;
}

/// The largest part a plugin may have is on its way, and what is said in the
/// chat comes before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_chat_passes_the_largest_part() {
    let folder = TempDir::new("parts");
    // More than a minute, of which the test needs a moment.
    let largest = Way {
        picture: (16 << 20) - 1000,
        rate: 2_000_000.0,
    };
    let half = HalfWay::new(226, &folder, largest).await;
    let channel_id = half.party.channel;
    for (from, to) in [
        (&half.party.owner, &half.member),
        (&half.member, &half.party.owner),
    ] {
        let send = v2::SendMessage {
            channel_id,
            text: "still here".to_owned(),
            ..v2::SendMessage::default()
        };
        let sent = soon(from.request(send)).await.expect("sent");
        let id = sent.id;
        wait_for(&mut to.reader(), |state| {
            let marker = state.read_states.get(channel_id);
            marker.is_some_and(|marker| marker.last_message_id >= id)
        })
        .await;
    }
    assert!(
        half.assets.received() < half.assets.size(),
        "the part was first"
    );
    // Nobody waits for it any more, and it is not kept.
    drop(half.assets);
    code(&half.member).await;
    kept(&half.client, 2).await;
    half.party.server.shutdown().await;
}
