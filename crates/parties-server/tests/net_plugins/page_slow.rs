//! Pages that take what is for them too slowly, or not at all.

use std::time::Duration;

use parties_proto::codes::StreamResetCode;
use parties_proto::limits::PAGE_WINDOW;
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_proto::v2::{OpenPage, PageClientFrame, PageEndReason};
use parties_proto::version::FEATURE_PLUGINS;
use parties_server::net::limits::NetLimits;

use super::activities::{as_fast_as_it_goes, obeys, started};
use super::messages::transport::raw;
use super::page::Page;
use super::page_bounds::{playing, playing_with};
use super::page_ends::heard_of;
use super::*;

/// It takes nothing: what may wait for it does, and then it is over. The
/// plugin and another page do not wait for it, nor for one that is told more
/// than it gets in the time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_does_not_read_loses_itself_and_holds_up_nobody() {
    let dir = TempDir::new("page-slow");
    let (server, [mut owner, bob, cleo], id) = playing(&dir).await;
    let general = owner.channel("general");
    let another = started(&mut owner, general).await;
    let mut third = Page::open(&cleo, another).await;
    let mut slow = Page::open(&bob, id).await;
    slow.says_taken = false;
    let mut quick = Page::open(&cleo, id).await;
    // As much as may wait for a page, and that twice.
    const COUNT: usize = 16;
    const LEN: usize = 60_000;
    let order = format!("party pour {id} {COUNT} {LEN}");
    assert_eq!(obeys(&mut owner, general, &order).await, "poured");
    for index in 0..COUNT {
        assert_eq!(quick.text().await.trim_end(), index.to_string());
    }
    let begin = Instant::now();
    assert_eq!(obeys(&mut owner, general, &order).await, "poured");
    assert_eq!(third.obeys("say third").await, "say third");
    let waited = begin.elapsed();
    for index in 0..COUNT {
        assert_eq!(quick.text().await.trim_end(), index.to_string());
    }
    // It has used up what it gets at once.
    let took = begin.elapsed();
    assert!(took >= Duration::from_secs(5), "{took:?}");
    assert!(waited * 2 < took, "{waited:?} of {took:?}");
    let (reason, heard) = slow.over().await;
    assert_eq!(reason, PageEndReason::TooSlow);
    // In order, as far as it said that it takes more.
    assert!(heard.len() * LEN <= PAGE_WINDOW, "{}", heard.len());
    assert!(
        heard
            .iter()
            .enumerate()
            .all(|(index, text)| text.trim_end() == index.to_string())
    );
    assert_eq!(quick.obeys("say on").await, "say on");
    // It opens again and begins anew.
    let mut again = Page::open(&bob, id).await;
    assert_eq!(again.obeys("say anew").await, "say anew");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A page whose client reads nothing off the network.
struct Stuck {
    stream: raw::Control,
    _client: raw::Client,
    _control: raw::Control,
}

impl Stuck {
    /// Of the first member after the owner.
    async fn open(server: &TestServer, activity_id: u64) -> Self {
        let mut transport = quinn::TransportConfig::default();
        transport.stream_receive_window(1000_u32.into());
        transport.keep_alive_interval(Some(Duration::from_secs(5)));
        let client = raw::connect_with_transport(server.address, transport).await;
        let hello = v2::Hello {
            protocol_minor: parties_proto::version::PROTOCOL_MINOR,
            features: vec![FEATURE_PLUGINS.to_owned()],
            client_name: "raw".to_owned(),
            client_version: "0".to_owned(),
            platform: "test".to_owned(),
        };
        let (connection, key) = (&client.connection, wire::key(2));
        let control = raw::sign_in_with(connection, &key, &hello.into()).await;
        let stream = raw::Control::open_with_type(connection, StreamType::Plugin.code()).await;
        let mut stuck = Self {
            stream,
            _client: client,
            _control: control,
        };
        let open = OpenPage {
            activity_id,
            language: "en".to_owned(),
        };
        stuck.write(ToServer::Open(open)).await;
        stuck
    }

    async fn write(&mut self, kind: ToServer) {
        let frame = PageClientFrame { kind: Some(kind) };
        self.stream.send(&frame).await;
    }
}

/// The network takes nothing from the server, so that it does not even get to
/// say that the page is over.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_whose_stream_takes_nothing_has_half_a_minute_and_then_five_seconds() {
    let dir = TempDir::new("page-stuck");
    let (server, [_owner, _bob, cleo], id) = playing(&dir).await;
    let mut asks = Page::open(&cleo, id).await;
    let mut stuck = Stuck::open(&server, id).await;
    let long = format!("say {}", "x".repeat(4000));
    stuck.write(ToServer::Message(long.into())).await;
    let begin = Instant::now();
    // It is the page the plugin heard of last.
    let view = loop {
        let heard = asks.obeys("heard").await;
        let mut opened = heard
            .split(' ')
            .filter_map(|word| word.strip_prefix("opened-"));
        if let (Some(_), Some(view)) = (opened.next(), opened.next_back()) {
            break view.parse().expect("a number");
        }
        assert!(begin.elapsed() < LONG, "the plugin hears of no page");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let heard = heard_of(&mut asks, view).await;
    let took = begin.elapsed();
    assert_eq!(heard.last(), Some(&format!("closed-{view}")));
    let in_time = Duration::from_secs(29)..Duration::from_secs(45);
    assert!(in_time.contains(&took), "{took:?}");

    // It reads again, too late for the reason.
    tokio::time::sleep(Duration::from_secs(8)).await;
    let mut some = [0; 512];
    let code = loop {
        match soon(stuck.stream.recv.read(&mut some)).await {
            Ok(Some(_)) => {}
            Err(quinn::ReadError::Reset(code)) => break u64::from(code),
            other => panic!("it is reset, and not {other:?}"),
        }
    };
    assert_eq!(code, u64::from(StreamResetCode::Cancelled.code()));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Others need what is under way to a page that takes nothing: it does not get
/// the five seconds of one that is over.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_cut_off_at_once_when_even_what_is_under_way_to_it_is_needed() {
    let dir = TempDir::new("page-cut");
    let limits = NetLimits {
        max_pages_held: 100_000,
        ..as_fast_as_it_goes()
    };
    let (server, [mut owner, _bob, cleo], id) = playing_with(&dir, limits).await;
    let general = owner.channel("general");
    let another = started(&mut owner, general).await;
    let mut stuck = Stuck::open(&server, id).await;
    // The time it is: the page is open.
    let mut some = [0; 1000];
    let first = soon(stuck.stream.recv.read(&mut some)).await;
    assert!(matches!(first, Ok(Some(_))), "{first:?}");
    let pour = |activity, len| format!("party pour {activity} 1 {len}");
    let long = pour(id, 60_000);
    assert_eq!(obeys(&mut owner, general, &long).await, "poured");
    // A part of it is there, so all of it is under way.
    let part = soon(stuck.stream.recv.read(&mut some)).await;
    assert!(matches!(part, Ok(Some(_))), "{part:?}");

    let mut other = Page::open(&cleo, another).await;
    let begin = Instant::now();
    let long = pour(another, 50_000);
    assert_eq!(obeys(&mut owner, general, &long).await, "poured");
    let code = soon(stuck.stream.recv.received_reset()).await;
    let took = begin.elapsed();
    let cancelled = u64::from(StreamResetCode::Cancelled.code());
    assert_eq!(code.map(|code| code.map(u64::from)), Ok(Some(cancelled)));
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(other.text().await.len(), 50_000);
    soon(server.server.shutdown()).await.expect("stopped");
}
