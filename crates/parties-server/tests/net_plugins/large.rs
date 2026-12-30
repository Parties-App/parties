//! The largest packages, and what everybody else notices of them.

use core::time::Duration;
use std::time::Instant;

use parties_proto::v2::upload_reply::Kind;
use parties_proto::v2::{self, PluginState, StatusCode, client_frame::Body};
use parties_testkit::TestPlugin;

use super::wire::{
    Raw, TempDir, claim, code, file_bytes, sha512, sign_in, soon, start, test_limits,
};
use super::{
    MIB, NOTHING, OWNER, announce, answer_to, install, list, list_now, on_disk, open, send_all,
};

/// Sends a package and has `friend` ask the world for something all the
/// while the server works on it, from its first byte to the answer: that
/// time, the longest the friend was without an answer, and what the server
/// said.
async fn meanwhile(
    owner: &mut Raw,
    friend: &mut Raw,
    package: &[u8],
) -> (Duration, Duration, Kind) {
    let token = announce(owner, package.len(), sha512(package)).await;
    let (mut send, mut replies) = open(owner, &token.expect("a token")).await;
    let began = Instant::now();
    let mut answered = began;
    let mut longest = Duration::ZERO;
    let end = async {
        send_all(&mut send, package).await;
        answer_to(package.len(), &mut replies).await
    };
    let mut end = core::pin::pin!(end);
    let end = loop {
        let state = Body::SetPresence(v2::SetPresence {
            presence: v2::Presence::Idle.into(),
        });
        tokio::select! {
            end = &mut end => break end,
            _ = friend.ok(state) => {}
        }
        longest = longest.max(answered.elapsed());
        answered = Instant::now();
        // As often as the server lets a member ask.
        tokio::time::sleep(Duration::from_millis(60)).await;
    };
    longest = longest.max(answered.elapsed());
    (began.elapsed(), longest, end.expect("an answer"))
}

/// All connections of this server share one thread, so that whatever holds it
/// up holds up the friend.
#[tokio::test]
async fn the_largest_package_holds_up_nobody_who_asks_the_world() {
    let dir = TempDir::new("plugin-large");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let text = owner.create_code().await;
    let friend = sign_in(&server, 2, Some(code(&text))).await;
    let mut friend = friend.expect("admitted");

    // As long as a package may be, and none: all of it is read for that.
    let junk = file_bytes(64 * MIB, 3);
    let (took, longest, end) = meanwhile(&mut owner, &mut friend, &junk).await;
    assert!(
        matches!(&end, Kind::Refused(status) if status.code() == StatusCode::Invalid),
        "{end:?}"
    );
    assert!(longest * 4 < took, "{longest:?} of {took:?}");
    assert!(on_disk(&dir).iter().eq(&NOTHING));

    // Close to the most that fits the rules for its parts, compressed as
    // little as can be.
    let plugin = TestPlugin::new("org.example.large", "1.0.0").with_weight(15 * MIB);
    let package = plugin.pack();
    assert!(package.len() > 30 * MIB);
    let (took, longest, end) = meanwhile(&mut owner, &mut friend, &package).await;
    assert!(matches!(end, Kind::Completed(_)), "{end:?}");
    // What the server did for the package took far longer than the friend
    // was ever without an answer.
    assert!(longest * 4 < took, "{longest:?} of {took:?}");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Reading a package takes a while. Nobody waits for it at the door, and until
/// it is done nothing is decided about the plugin.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_starts_listens_before_it_has_read_its_packages() {
    let dir = TempDir::new("plugin-start");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let plugin = TestPlugin::new("org.example.large", "1.0.0").with_weight(15 * MIB);
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    let enable = Body::EnablePlugin(v2::EnablePlugin {
        plugin_id: "org.example.large".to_owned(),
        enabled: true,
    });
    owner.ok(enable.clone()).await;
    let read = list(&mut owner).await;
    soon(server.server.shutdown()).await.expect("stopped");

    let server = start(dir.path(), test_limits());
    let owner = sign_in(&server, OWNER, None).await;
    let mut owner = owner.expect("a member");
    let info = list_now(&mut owner).await.remove(0).info;
    assert_eq!((info.state(), info.enabled), (PluginState::Checking, true));
    let refused = owner.request(enable).await.status.expect("a refusal");
    assert_eq!(refused.code(), StatusCode::FailedPrecondition);
    assert_eq!(list(&mut owner).await, read);
    soon(server.server.shutdown()).await.expect("stopped");
}
