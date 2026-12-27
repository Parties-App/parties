//! The window while something holds the client database: it goes on showing
//! what the party says (`docs/architecture/08-client-design.md` section 6.4).

#![cfg(feature = "live")]

mod live_support;

use core::time::Duration;
use std::sync::mpsc;

use live_support::{GENERAL, Live, TestServer, channel, snapshot, soon};
use parties_identity::Host;
use parties_proto::v2::{self, ChannelKind, ServerSettings, event};
use parties_store::{NewParty, PartyAddress, Timestamp};
use tokio::sync::oneshot;

/// What the party calls itself while the database is held: each a change of
/// the engine too, whose list of sessions has the name.
const NAMES: [&str; 8] = [
    "Late Shift",
    "Early Shift",
    "Day Shift",
    "Long Shift",
    "Short Shift",
    "Split Shift",
    "Swing Shift",
    "No Shift",
];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_follows_the_party_while_the_database_is_held() {
    let mut server = TestServer::start(1, snapshot("Night Shift"));
    let live = Live::start().await;
    live.join(&server).await;
    let mut peer = server.peer().await;
    live.settled().await;

    // Held until `let_go` is gone, which it also is when this test fails.
    let (held, is_held) = oneshot::channel();
    let (let_go, waits) = mpsc::channel::<()>();
    let holding = live.core.with_store(move |store| {
        held.send(()).expect("the test waits");
        let _ = waits.recv();
        // What is only there for a reading that comes after this.
        let host = Host::from_ip([127, 0, 0, 1].into()).expect("an address");
        let address = PartyAddress::new(host, 9).expect("a port");
        store
            .add_party(
                &NewParty::new(address, "Cinema Sunday"),
                Timestamp::from_unix_millis(1_760_000_000_000),
            )
            .expect("the party is added");
    });
    tokio::pin!(holding);
    tokio::select! {
        _ = &mut holding => panic!("the database is held"),
        held = soon(is_held) => held.expect("the database is there"),
    }
    let reads = live.core.database_reads();
    live.core.notice(false, "a notice that leaves by itself");

    for (number, name) in (2..).zip(NAMES) {
        let settings = ServerSettings {
            revision: number,
            name: name.to_owned(),
            ..ServerSettings::default()
        };
        peer.event(event::Body::ServerUpdated(v2::ServerUpdated {
            settings: Some(settings),
            owner_id: 0,
        }))
        .await;
        let room = format!("room-{number}");
        peer.event(event::Body::ChannelUpdated(v2::ChannelUpdated {
            channels: vec![channel(GENERAL, ChannelKind::Text, &room)],
        }))
        .await;
        live.until("what the party says while the database is held", |state| {
            state.party.name == name && state.chat.name == room
        })
        .await;
    }
    let state = live
        .until("no notice any more", |state| state.toasts.is_empty())
        .await;
    assert_eq!(live.core.database_reads(), reads, "nothing could be read");
    assert_eq!(state.home.parties.len(), 1);

    drop(let_go);
    soon(holding).await.expect("the core is running");
    live.until("the rows of the database", |state| {
        let mut parties = state.home.parties.iter();
        parties.any(|party| party.name == "Cinema Sunday")
    })
    .await;
    // Every change asked for a reading. The one that was waiting for the
    // database counts for itself, and one more for all the others. This
    // only shows that they do not pile up: the party is found by the first.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let read = live.core.database_reads() - reads;
    assert!((1..=2).contains(&read), "{read} readings");
}
