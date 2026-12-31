//! A plugin that takes nothing, and whoever goes on talking to it.

use std::time::Duration;

use parties_proto::limits::{MAX_OPEN_PAGES, PAGE_FRAME_OVERHEAD};
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_server::net::limits::NetLimits;

use super::activities::{
    as_fast_as_it_goes, command, give, plays, plays_as, started, started_as, three,
};
use super::page::{Heard, Page, in_time};
use super::voice::BUSY;
use super::*;

const KIB: usize = 1024;

/// Somebody says to it what they may, goes, and signs in again, over and over.
/// The page of another plugin, for which more waits than for any of theirs,
/// stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_signs_in_anew_at_a_plugin_that_hangs_costs_no_other_one_a_page() {
    let dir = TempDir::new("page-hangs");
    let limits = NetLimits {
        // What one member has at a plugin, what waits for the page of the
        // other one, and a bit.
        max_pages_held: 1600 * KIB,
        ..as_fast_as_it_goes()
    };
    let server = start(dir.path(), limits);
    let [mut owner, bob, cleo] = three(&server).await;
    drop(bob);
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    plays_as(&mut owner, BUSY, &[general]).await;
    let hangs = started(&mut owner, general).await;
    let other = started_as(&mut owner, BUSY, general).await;

    let mut innocent = Page::open(&cleo, other).await;
    innocent.says_taken = false;
    innocent.tell(&format!("party pour {other} 8 60000")).await;
    // As far as it goes when nothing is said to be taken.
    for index in 0..4 {
        assert_eq!(innocent.text().await.trim_end(), index.to_string());
    }
    give(&mut owner, 1001, command(general, "obey", "strain loop")).await;

    let long = Bytes::from(vec![b'x'; 16 * KIB - PAGE_FRAME_OVERHEAD]);
    for _ in 0..5 {
        let bob = sign_in(&server, 2, None).await.expect("a member");
        let mut pages = Vec::new();
        for _ in 0..MAX_OPEN_PAGES {
            let mut page = Page::ask(&bob, hangs).await;
            for _ in 0..16 {
                // Their own page may end for it.
                let _ = page.write(ToServer::Message(long.clone())).await;
            }
            pages.push(page);
        }
        // What may get to the plugin does.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let shortly = tokio::time::timeout(Duration::from_secs(1), innocent.next()).await;
    assert!(
        matches!(shortly, Err(_) | Ok(Heard::Time(_))),
        "{shortly:?}"
    );
    in_time(server.server.shutdown()).await.expect("stopped");
}
