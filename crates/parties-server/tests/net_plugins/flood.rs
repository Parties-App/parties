//! A plugin that starts, changes and ends activities as fast as it can.

use parties_plugin_host::limits::{
    MAX_STARTS, STARTS_IN, STATUS_LEN_A_SECOND, STATUS_LEN_AT_ONCE, STATUS_OVERHEAD,
};
use parties_proto::prost::Message as _;
use parties_proto::v2::event;
use parties_server::net::limits::NetLimits;

use super::activities::{as_fast_as_it_goes, obeys, plays, started, three};
use super::*;

/// How long nobody reads what the server sends.
const ASLEEP: Duration = Duration::from_secs(6);

/// Before it was held to anything it told each client of some 3,800 events in
/// five seconds, 5.5 MB, and whoever read slowly lost the connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_floods_drives_nobody_out() {
    let dir = TempDir::new("plugin-flood");
    let limits = NetLimits {
        outbox_bytes: 128 * 1024,
        ..as_fast_as_it_goes()
    };
    let server = start(dir.path(), limits);
    let [mut owner, _bob, mut cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    assert_eq!(obeys(&mut owner, general, "flood").await, "ok");
    let begin = Instant::now();
    started(&mut owner, general).await;
    tokio::time::sleep(ASLEEP).await;

    let word = v2::SendMessage {
        channel_id: general,
        text: "a word".to_owned(),
        ..Default::default()
    };
    owner.ok(Body::SendMessage(word)).await;
    let is_word = |event: &v2::Event| match &event.body {
        Some(event::Body::MessageCreated(created)) => {
            let message = created.message.as_ref();
            message.is_some_and(|message| message.text == "a word")
        }
        _ => false,
    };
    cleo.event(is_word).await;
    let lasted = begin.elapsed().as_secs_f64();
    assert_eq!(server.server.probe().outbox_overflows, 0);

    let (mut starts, mut ends, mut lines, mut len) = (0, 0, 0, 0);
    for event in &cleo.events {
        match &event.body {
            Some(event::Body::ActivityStarted(_)) => starts += 1,
            Some(event::Body::ActivityEnded(_)) => ends += 1,
            Some(event::Body::ActivityUpdated(_)) => {
                lines += 1;
                len += event.encoded_len();
            }
            _ => {}
        }
    }
    // One is the owner's.
    let windows = (lasted / STARTS_IN.as_secs_f64()).ceil() as usize;
    assert!(starts > MAX_STARTS, "it floods: {starts}");
    assert!(starts <= 1 + MAX_STARTS * windows, "{starts} in {lasted} s");
    assert!(ends <= starts && lines <= starts);
    let most = f64::from(STATUS_LEN_AT_ONCE) + lasted * f64::from(STATUS_LEN_A_SECOND);
    assert!(lines > 0 && len as f64 <= most, "{len} bytes in {lasted} s");
    // What was reckoned for what is around a line is enough.
    let status = |event: &v2::Event| match &event.body {
        Some(event::Body::ActivityUpdated(updated)) => updated.status.clone(),
        _ => None,
    };
    for (event, status) in cleo.events.iter().filter_map(|e| Some((e, status(e)?))) {
        assert!(event.encoded_len() <= status.encoded_len() + STATUS_OVERHEAD as usize);
    }
    soon(server.server.shutdown()).await.expect("stopped");
}
