//! A server that changes what its plugins are all the time
//! (`docs/architecture/21-plugins.md` section 7): what failed stays known, faces
//! come at a pace, and what is in use is counted whatever it is called now.

#[path = "support/parts_server.rs"]
mod parts_server;
mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use parties_core::limits::{
    FACE_FETCHES, FACE_READS, MAX_PARTS_IN_USE, MAX_PARTS_IN_USE_OF_ALL, PART_TIME,
    PART_VERSIONS_IN_A_PLACE,
};
use parties_core::{ConnectionState, PartError, SessionHandle, SessionState};
use parties_plugin_api::Package;
use parties_proto::bytes::Bytes;
use parties_proto::codes::CloseCode;
use parties_proto::limits::MAX_PLUGINS;
use parties_proto::v2::{self, Plugin, Ready, event};
use parties_testkit::TestPlugin;
use parts_server::*;
use support::real::TempDir;
use support::{Client, Peer, TestServer, snapshot, soon, wait_for};

/// The parts of this version of the plugin, different from those of any other.
fn version(turn: usize) -> Parts {
    let package = TestPlugin::new(CARDS, &format!("1.0.{turn}"));
    let package = package.with_picture("ace.png", 1000, turn as u64);
    Parts::in_package(&Package::read(&package.pack()).expect("a package"))
}

fn has_face(state: &SessionState, face: &Bytes) -> bool {
    let has = state.plugins.faces.get(CARDS);
    has.is_some_and(|has| has.sha512()[..] == part(face).sha512)
}

async fn gets_face(member: &SessionHandle, face: &Bytes) {
    wait_for(&mut member.reader(), |state| has_face(state, face)).await;
}

/// Answers every download with the bytes of that hash, and counts them.
fn serves(peer: &Peer, files: Vec<Bytes>, count: &Arc<AtomicUsize>) {
    let files: BTreeMap<_, _> = files
        .into_iter()
        .map(|file| (part(&file).sha512, file))
        .collect();
    let (connection, count) = (peer.connection.clone(), Arc::clone(count));
    tokio::spawn(async move {
        while let Some(fetch) = Fetch::on(&connection).await {
            count.fetch_add(1, Ordering::Relaxed);
            let file = files[&fetch.sha512].clone();
            fetch.gives(&file).await;
        }
    });
}

/// Whoever names another part in between, or closes the connection, does not
/// have the one that was wrong asked for again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_wrong_stays_so_when_it_is_named_again() {
    let mut stage = Stage::with_face(192, |_| {}).await;
    let wrong = stage.parts.plugin(CARDS);
    let mut asked = stage.asks().await;
    Fetch::next(&stage.peer)
        .await
        .gives(b"something else")
        .await;
    assert_eq!(soon(asked.ready()).await.err(), Some(PartError::Wrong));
    let another = Plugin {
        assets: Some(part(b"another")),
        ..wrong.clone()
    };
    stage.names(another.clone()).await;
    stage.names(wrong.clone()).await;
    stage.has_not(&PartError::Wrong).await;
    stage.names(another).await;
    stage.reconnects().await;
    // The snapshot names the first again.
    stage.has_named(&wrong).await;
    stage.has_not(&PartError::Wrong).await;

    // A session that was over for a while and came back.
    let removed = v2::Removed {
        kind: v2::RemovalKind::Kicked.into(),
        ..v2::Removed::default()
    };
    stage.peer.event(event::Body::Removed(removed)).await;
    stage.peer.close(CloseCode::Kicked);
    let is_over =
        |state: &SessionState| matches!(state.connection, ConnectionState::Disconnected(_));
    wait_for(&mut stage.member.reader(), is_over).await;
    assert!(stage.client.engine.reconnect(stage.member.id()).await);
    stage.peer = stage.server.peer().await;
    let is_back = |state: &SessionState| state.connection.is_connected();
    wait_for(&mut stage.member.reader(), is_back).await;
    stage.has_named(&wrong).await;
    stage.has_not(&PartError::Wrong).await;
}

/// Each face is new and right, and each would be written to the disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_with_a_new_face_every_moment_is_not_kept_up_with() {
    let burst = FACE_FETCHES.burst as usize;
    let versions: Vec<_> = (0..burst + 40).map(version).collect();
    let faces: Vec<_> = versions.iter().map(|parts| parts.face.clone()).collect();
    let plugins: Vec<_> = versions.iter().map(|parts| parts.plugin(CARDS)).collect();
    let count = Arc::new(AtomicUsize::new(0));
    let first = vec![plugins[0].clone()];
    let mut stage = Stage::with(193, version(0), first, PART_TIME).await;
    serves(&stage.peer, faces.clone(), &count);
    gets_face(&stage.member, &faces[0]).await;
    for turn in 1..burst {
        stage.names(plugins[turn].clone()).await;
        gets_face(&stage.member, &faces[turn]).await;
    }
    assert_eq!(count.load(Ordering::Relaxed), burst);
    for plugin in &plugins[burst..burst + 20] {
        stage.names(plugin.clone()).await;
        stage.is_well().await;
    }
    // It is no way around it to close the connection.
    let next = plugins[burst + 20].clone();
    stage
        .server
        .script(|script| script.ready.plugins = vec![next.clone()]);
    stage.reconnects().await;
    serves(&stage.peer, faces.clone(), &count);
    stage.has_named(&next).await;
    for plugin in &plugins[burst + 21..] {
        stage.names(plugin.clone()).await;
        stage.is_well().await;
    }
    assert_eq!(count.load(Ordering::Relaxed), burst);
    // The plugin has the last face that came, and all else goes on.
    assert!(has_face(&stage.member.state(), &faces[burst - 1]));
    let kept = stage.client.engine.picture_cache().usage();
    assert_eq!(kept.expect("it keeps files").plugins.files, burst);
}

/// They are on the disk, and nothing is fetched. They are three, for the one a
/// plugin had before is kept in memory.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn faces_that_are_kept_are_read_at_a_pace_as_well() {
    let three = [version(1), version(2), version(3)];
    let faces = three.each_ref().map(|parts| parts.face.clone());
    let plugins = three.each_ref().map(|parts| parts.plugin(CARDS));
    let count = Arc::new(AtomicUsize::new(0));
    let first = vec![plugins[0].clone()];
    let mut stage = Stage::with(194, version(1), first, PART_TIME).await;
    serves(&stage.peer, faces.to_vec(), &count);
    gets_face(&stage.member, &faces[0]).await;
    let burst = FACE_READS.burst as usize;
    for turn in 1..burst {
        stage.names(plugins[turn % 3].clone()).await;
        gets_face(&stage.member, &faces[turn % 3]).await;
    }
    let reads = |stage: &Stage| {
        let counters = stage.client.engine.picture_cache().counters();
        counters.hits + counters.misses
    };
    let before = reads(&stage);
    for turn in burst..burst + 40 {
        stage.names(plugins[turn % 3].clone()).await;
        stage.is_well().await;
    }
    assert_eq!((reads(&stage), count.load(Ordering::Relaxed)), (before, 3));
}

/// A server with as many plugins as it may have starts again and again. It names
/// none of them until it runs, and each has its face at once then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn faces_outlast_the_restarts_of_their_server() {
    let stage = Stage::with(197, version(0), Vec::new(), PART_TIME).await;
    faces_outlast_restarts(stage).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn faces_outlast_restarts_without_a_disk() {
    let (client, folder) = (Client::new(198), TempDir::new("parts"));
    let stage = Stage::of(198, version(0), Vec::new(), client, folder).await;
    faces_outlast_restarts(stage).await;
}

async fn faces_outlast_restarts(mut stage: Stage) {
    let ids: Vec<_> = (0..MAX_PLUGINS)
        .map(|one| format!("org.example.p{one}"))
        .collect();
    let parts: Vec<_> = ids.iter().map(|id| Parts::of(id)).collect();
    let faces: Vec<_> = parts.iter().map(|parts| parts.face.clone()).collect();
    let plugins = ids.iter().zip(&parts).map(|(id, parts)| parts.plugin(id));
    let plugins: Vec<_> = plugins.collect();
    let count = Arc::new(AtomicUsize::new(0));
    serves(&stage.peer, faces.clone(), &count);
    for plugin in &plugins {
        stage.names(plugin.clone()).await;
    }
    stage.has_faces(MAX_PLUGINS).await;
    let reads = |stage: &Stage| {
        let counters = stage.client.engine.picture_cache().counters();
        counters.hits + counters.misses
    };
    let before = reads(&stage);
    for turn in 0..10 {
        stage.reconnects().await;
        serves(&stage.peer, faces.clone(), &count);
        let runs_none = |state: &SessionState| state.plugins.running.is_empty();
        wait_for(&mut stage.member.reader(), runs_none).await;
        stage.has_faces(0).await;
        // Sometimes it ends again before all of them run.
        let running = if turn % 3 == 1 { 20 } else { MAX_PLUGINS };
        for plugin in &plugins[..running] {
            stage.names(plugin.clone()).await;
            // Not a little later: with the word that it runs.
            let state = stage.member.state();
            let face = state.plugins.faces.get(&plugin.id);
            let named = plugin.face.as_ref().expect("a face");
            assert!(face.is_some_and(|face| face.sha512()[..] == named.sha512));
        }
        stage.has_faces(running).await;
    }
    assert_eq!(count.load(Ordering::Relaxed), MAX_PLUGINS);
    assert_eq!(reads(&stage), before);
}

/// The old one is there until the new one is, also when that takes more than one
/// try. Only one that will never be right takes it away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_old_face_stays_until_the_new_one_is_there() {
    let mut stage = Stage::with_face(199, |_| {}).await;
    let had = stage.parts.face.clone();
    let next = version(2);
    stage.names(next.plugin(CARDS)).await;
    let mut fetch = Fetch::next(&stage.peer).await;
    let mut asked = stage.asks().await;
    assert_eq!(fetch.sha512, part(&next.face).sha512);
    fetch.accepts(next.face.len()).await;
    fetch.send.finish().expect("it ends early");
    // What comes next is asked for when the face was dealt with.
    Fetch::next(&stage.peer).await.gives(&next.assets).await;
    soon(asked.ready()).await.expect("they come");
    assert!(has_face(&stage.member.state(), &had));

    let other = Parts::of("org.example.other").face;
    let wrong = Plugin {
        face: Some(part(&other)),
        ..next.plugin(CARDS)
    };
    stage.names(wrong).await;
    Fetch::next(&stage.peer).await.gives(&other).await;
    stage.has_faces(0).await;
    // The version before is installed again.
    stage.names(stage.parts.plugin(CARDS)).await;
    assert!(has_face(&stage.member.state(), &had));
}

/// What callers have of the versions before is in memory like the rest: two of
/// them have a place together, and no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parts_of_versions_that_were_replaced_are_in_use() {
    let most = PART_VERSIONS_IN_A_PLACE * MAX_PARTS_IN_USE;
    let versions: Vec<_> = (0..=most).map(version).collect();
    let mut stage = Stage::with(195, version(0), Vec::new(), PART_TIME).await;
    let files = versions
        .iter()
        .flat_map(|parts| [&parts.face, &parts.assets]);
    serves(&stage.peer, files.cloned().collect(), &Arc::default());
    let mut held = Vec::new();
    for parts in &versions[..most] {
        stage.names(parts.plugin(CARDS)).await;
        let mut asked = stage.asks().await;
        let assets = soon(asked.ready()).await.expect("they come");
        // Only a picture of it, as a page has that shows one.
        held.push(assets.files["ace.png"].clone());
    }
    stage.names(versions[most].plugin(CARDS)).await;
    let refused = soon(stage.member.plugin_assets(CARDS)).await;
    assert_eq!(refused.err(), Some(PartError::TooMany));
    // The same again is another one in memory for as long as nobody has it all.
    held.pop();
    let mut asked = stage.asks().await;
    soon(asked.ready()).await.expect("there is room");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn all_parties_together_have_so_many_parts_in_use() {
    let ids: Vec<_> = (0..MAX_PARTS_IN_USE)
        .map(|one| format!("org.example.p{one}"))
        .collect();
    let parts: Vec<_> = ids.iter().map(|id| Parts::of(id)).collect();
    let plugins = ids.iter().zip(&parts).map(|(id, parts)| parts.plugin(id));
    let plugins: Vec<_> = plugins.collect();
    let sessions = MAX_PARTS_IN_USE_OF_ALL / MAX_PARTS_IN_USE;
    let client = Client::new(196);
    let (mut held, mut servers) = (Vec::new(), Vec::new());
    for seed in (196..).take(sessions + 1) {
        let ready = Ready {
            plugins: plugins.clone(),
            ..snapshot("Night Shift")
        };
        let server = TestServer::start(seed, ready);
        let session = client.join(&server).await;
        servers.push(server);
        let member = client.engine.session(session).expect("the session");
        for id in &ids {
            let asked = soon(member.plugin_assets(id)).await;
            if held.len() < MAX_PARTS_IN_USE_OF_ALL {
                held.push(asked.expect("there is room"));
            } else {
                assert_eq!(asked.err(), Some(PartError::TooMany));
            }
        }
    }
}
