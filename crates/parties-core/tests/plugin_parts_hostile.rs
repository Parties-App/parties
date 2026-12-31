//! Parts of plugins from a server that a test answers for, right or wrong
//! (`docs/architecture/21-plugins.md` section 7).

#[path = "support/parts_server.rs"]
mod parts_server;
mod support;

use core::time::Duration;

use parties_core::PartError;
use parties_core::limits::PART_TIME;
use parties_plugin_api::limits::{MAX_ASSETS_LEN, MAX_FACE_LEN};
use parties_proto::codes::StreamResetCode;
use parties_proto::v2::{self, Plugin, StatusCode, download_reply, event};
use parties_transport::StreamError;
use parts_server::*;
use support::{soon, wait_for};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn other_bytes_than_were_named_are_neither_kept_nor_asked_for_again() {
    let mut damaged = Parts::of(CARDS).assets.to_vec();
    damaged[1000] ^= 1;
    let mut longer = Parts::of(CARDS).assets.to_vec();
    longer.push(0);
    let named = longer.len() - 1;
    // Each with the length it is said to have, and what comes then.
    let cases = [
        (named, damaged),
        (named, longer.clone()),
        (named + 1, longer.clone()),
        (0, Vec::new()),
    ];
    for (turn, (said, bytes)) in (0_u8..).zip(cases) {
        let mut stage = Stage::with_face(170 + turn, |_| {}).await;
        let mut asked = stage.asks().await;
        let mut fetch = Fetch::next(&stage.peer).await;
        fetch.accepts(said).await;
        let _ = fetch.send.write_all(&bytes).await;
        let _ = fetch.send.finish();
        stage.refuses(&mut asked, &PartError::Wrong).await;
    }
}

/// A part that comes as it was named, and is none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_no_part_is_not_kept() {
    let archive = parties_plugin_api::fuzzing::archive;
    let png = [&b"\x89PNG\r\n\x1a\n"[..], &vec![0; 65 << 20]].concat();
    let cases = [
        archive(&[("assets/big.png", &png)]),
        archive(&[("assets/ace.png", b"<html>")]),
        archive(&[("assets/../ace.png", b"")]),
        archive(&[("plugin.toml", b"")]),
        vec![0; 100_000],
    ];
    drop(png);
    for (turn, bytes) in (0_u8..).zip(cases) {
        assert!(
            bytes.len() < MAX_ASSETS_LEN,
            "it is refused before it is read"
        );
        let named = part(&bytes);
        let mut stage = Stage::with_face(175 + turn, |plugin| plugin.assets = Some(named)).await;
        let mut asked = stage.asks().await;
        Fetch::next(&stage.peer).await.gives(&bytes).await;
        let error = soon(asked.ready()).await.expect_err("it is no part");
        assert!(matches!(error, PartError::Unreadable(_)), "{turn}: {error}");
        stage.refuses(&mut asked, &error).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_part_that_is_longer_than_any_may_be_is_not_asked_for() {
    let max = MAX_ASSETS_LEN as u64;
    let mut stage = Stage::with_face(181, |plugin| {
        plugin.assets.as_mut().expect("some").size = max + 1;
    })
    .await;
    let size = max + 1;
    stage.has_not(&PartError::TooLong { size, max }).await;
    // To the byte it may be.
    let stage = Stage::with_face(182, |plugin| {
        plugin.assets.as_mut().expect("some").size = max;
    })
    .await;
    let asked = stage.asks().await;
    Fetch::next(&stage.peer).await;
    assert_eq!(asked.size(), max);
}

/// Bytes that come one after the other for as long as it takes, and a server
/// that says nothing at all.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_part_has_a_time_and_then_its_stream_is_free() {
    // The time that its length adds is less than a second.
    let size = 10_000;
    for (seed, answers) in [(183, true), (184, false)] {
        let parts = Parts::of(CARDS);
        let mut plugin = parts.plugin(CARDS);
        plugin.assets.as_mut().expect("some").size = size as u64;
        // The face is not asked for: it would have as little time.
        plugin.face.as_mut().expect("one").size = MAX_FACE_LEN as u64 + 1;
        let patience = Duration::from_millis(500);
        let mut stage = Stage::with(seed, parts, vec![plugin], patience).await;
        let mut asked = stage.asks().await;
        let mut fetch = Fetch::next(&stage.peer).await;
        if answers {
            fetch.accepts(size).await;
            let stopped = tokio::spawn(fetch.until_stopped());
            stage.refuses(&mut asked, &PartError::TooSlow).await;
            let stopped = soon(stopped).await.expect("it ends");
            assert_eq!(stopped, StreamError::Stopped(StreamResetCode::Cancelled));
        } else {
            stage.refuses(&mut asked, &PartError::TooSlow).await;
        }
    }
}

/// A face that is wrong is not there, and the plugin is, with all the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_without_a_right_face_runs_without_one() {
    let other = Parts::of("org.example.other").face;
    let named = part(&other);
    let mut stage = Stage::new(185, |plugin| plugin.face = Some(named)).await;
    Fetch::next(&stage.peer).await.gives(&other).await;
    // The next in the queue is the part somebody asks for: the face was dealt
    // with, and it is not asked for again.
    let mut asked = stage.asks().await;
    let fetch = Fetch::next(&stage.peer).await;
    assert_eq!(fetch.sha512, part(&stage.parts.assets).sha512);
    fetch.gives(&stage.parts.assets).await;
    assert_eq!(soon(asked.ready()).await.expect("they come").files.len(), 1);
    assert!(stage.member.state().plugins.faces.is_empty());
    assert!(stage.member.state().plugins.running.contains_key(CARDS));
    stage.is_well().await;
}

/// All who ask at the same time wait for one fetch, and it goes on for as long
/// as one of them waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_part_is_fetched_for_all_who_wait_and_no_longer_than_one_does() {
    let stage = Stage::with_face(186, |_| {}).await;
    let (first, mut second) = (stage.asks().await, stage.asks().await);
    let mut fetch = Fetch::next(&stage.peer).await;
    let assets = stage.parts.assets.clone();
    fetch.accepts(assets.len()).await;
    let (start, rest) = assets.split_at(50_000);
    fetch.send.write_all(start).await.expect("sent");
    for one in [&first, &second] {
        let begun = async {
            while one.received() < start.len() as u64 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        soon(begun).await;
    }
    drop(first);
    fetch.send.write_all(rest).await.expect("sent");
    fetch.send.finish().expect("finished");
    let has = soon(second.ready()).await.expect("they come");
    assert_eq!(second.received(), assets.len() as u64);
    // It is still in use: whoever asks now has it at once.
    let mut third = stage.asks().await;
    assert_eq!(soon(third.ready()).await.as_ref(), Ok(&has));

    let stage = Stage::with_face(187, |_| {}).await;
    let (first, second) = (stage.asks().await, stage.asks().await);
    let mut fetch = Fetch::next(&stage.peer).await;
    fetch.accepts(assets.len()).await;
    drop((first, second));
    let stopped = fetch.until_stopped().await;
    assert_eq!(stopped, StreamError::Stopped(StreamResetCode::Cancelled));
    // It did not fail: it may be asked for again at once.
    let mut again = stage.asks().await;
    Fetch::next(&stage.peer).await.gives(&assets).await;
    soon(again.ready()).await.expect("they come");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_part_goes_on_with_the_next_connection() {
    let mut stage = Stage::with_face(188, |_| {}).await;
    let mut asked = stage.asks().await;
    let mut fetch = Fetch::next(&stage.peer).await;
    fetch.accepts(stage.parts.assets.len()).await;
    stage.reconnects().await;
    Fetch::next(&stage.peer)
        .await
        .gives(&stage.parts.assets)
        .await;
    soon(asked.ready()).await.expect("they come");
    // The face is in the state and was not asked for again; a plugin that was
    // replaced while the connection was gone is heard of with the next.
    drop(asked);
    let files = soon(stage.client.engine.picture_cache().clear()).await;
    assert_eq!(files.expect("it keeps files").files(), 0);
    let mut asked = stage.asks().await;
    let _fetch = Fetch::next(&stage.peer).await;
    stage.server.script(|script| script.ready.plugins.clear());
    stage.reconnects().await;
    let outcome = soon(asked.ready()).await;
    assert_eq!(outcome.err(), Some(PartError::Replaced));
}

/// The server says it has none, or breaks off: that is said, and it is no
/// reason to never ask again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_is_told_and_does_not_last() {
    let mut stage = Stage::with_face(189, |_| {}).await;
    let mut asked = stage.asks().await;
    let mut fetch = Fetch::next(&stage.peer).await;
    fetch
        .says(v2::DownloadReply {
            kind: Some(download_reply::Kind::Refused(v2::Status {
                code: StatusCode::NotFound.into(),
                ..v2::Status::default()
            })),
        })
        .await;
    fetch.send.finish().expect("finished");
    let error = soon(asked.ready()).await.expect_err("there is none");
    assert!(matches!(error, PartError::NotSent(_)), "{error}");
    stage.has_not(&error).await;
    // An update names another, and nothing of it failed yet.
    let update = v2::PluginChanged {
        plugin: Some(Plugin {
            assets: Some(part(b"another")),
            ..stage.parts.plugin(CARDS)
        }),
    };
    stage.peer.event(event::Body::PluginChanged(update)).await;
    let mut reader = stage.member.reader();
    let another = part(b"another");
    wait_for(&mut reader, |state| {
        state.plugins.running[CARDS].assets.as_ref() == Some(&another)
    })
    .await;
    let _asked = stage.asks().await;
    assert_eq!(Fetch::next(&stage.peer).await.sha512, another.sha512);
}

/// As many plugins as a server may have: their faces come one after the other,
/// and what somebody asks for comes before those that are left.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn faces_come_one_after_the_other_and_wait_for_what_is_asked() {
    let ids: Vec<_> = (0..32)
        .map(|one| format!("org.example.p{one:02}"))
        .collect();
    let parts: Vec<_> = ids.iter().map(|id| Parts::of(id)).collect();
    let plugins = ids.iter().zip(&parts).map(|(id, parts)| parts.plugin(id));
    let mut stage = Stage::with(190, Parts::of(CARDS), plugins.collect(), PART_TIME).await;
    let first = Fetch::next(&stage.peer).await;
    assert_eq!(first.plugin, ids[0]);
    // The rest of the client goes on meanwhile.
    stage.is_well().await;
    let mut asked = soon(stage.member.plugin_assets(&ids[31]))
        .await
        .expect("some");
    first.gives(&parts[0].face).await;
    let second = Fetch::next(&stage.peer).await;
    assert_eq!(second.sha512, part(&parts[31].assets).sha512);
    second.gives(&parts[31].assets).await;
    soon(asked.ready()).await.expect("they come");
    for (id, parts) in ids.iter().zip(&parts).skip(1) {
        let fetch = Fetch::next(&stage.peer).await;
        assert_eq!(&fetch.plugin, id);
        // A second one would be asked for before this request.
        stage.is_well().await;
        fetch.gives(&parts.face).await;
    }
    stage.has_faces(32).await;

    // The parts of so many are in use and of no more, and one that is not in
    // use any more makes room. The picture is the same in all of them, so that
    // it is not fetched again.
    let mut held = vec![asked];
    for id in &ids[..3] {
        let mut asked = soon(stage.member.plugin_assets(id)).await.expect("some");
        soon(asked.ready()).await.expect("they come");
        held.push(asked);
    }
    let refused = soon(stage.member.plugin_assets(&ids[3])).await;
    assert_eq!(refused.err(), Some(PartError::TooMany));
    held.pop();
    let more = soon(stage.member.plugin_assets(&ids[3])).await;
    assert!(more.is_ok(), "{more:?}");
}
