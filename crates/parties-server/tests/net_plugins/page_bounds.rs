//! What a page may not do, and what it loses when it does: itself, and no page
//! of anybody else.

use std::time::Duration;

use parties_proto::codes::StreamResetCode;
use parties_proto::limits::{MAX_OPEN_PAGES, MAX_PAGE_REQUEST_LEN, RateClass, RateLimit};
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_proto::v2::{OpenPage, PageEndReason};
use parties_server::net::limits::{
    MAX_BIDI_STREAMS_PER_CONNECTION, MAX_BIDI_STREAMS_WITH_PLUGINS, NetLimits,
};

use super::activities::{as_fast_as_it_goes, plays, started, three};
use super::messages::Old;
use super::messages::transport::raw;
use super::page::{Heard, Page};
use super::page_ends::heard_of;
use super::pages::number;
use super::*;

/// What a stream that cannot be opened is waited for.
const SHORTLY: Duration = Duration::from_millis(500);

/// A server with an activity in `general`, its owner and two members.
pub async fn playing(dir: &TempDir) -> (TestServer, [Raw; 3], u64) {
    playing_with(dir, as_fast_as_it_goes()).await
}

pub async fn playing_with(dir: &TempDir, limits: NetLimits) -> (TestServer, [Raw; 3], u64) {
    let server = start(dir.path(), limits);
    let mut members = three(&server).await;
    let general = members[0].channel("general");
    plays(&mut members[0], &[general]).await;
    let id = started(&mut members[0], general).await;
    (server, members, id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_has_four_pages_and_streams_for_them_and_an_old_one_none() {
    let dir = TempDir::new("page-count");
    let (server, [_owner, bob, cleo], id) = playing(&dir).await;
    let mut pages = Vec::new();
    for _ in 0..MAX_OPEN_PAGES {
        pages.push(Page::open(&bob, id).await);
    }
    // With them it has as many other streams as a client without pages, and
    // the control stream is one.
    let connection = &bob.session.connection;
    let mut others = Vec::new();
    for _ in 1..MAX_BIDI_STREAMS_PER_CONNECTION {
        others.push(
            soon(connection.open_stream(StreamType::Bulk))
                .await
                .expect("a stream"),
        );
    }
    let one_more = tokio::time::timeout(SHORTLY, connection.open_stream(StreamType::Bulk));
    assert!(one_more.await.is_err(), "there are no more");
    drop(others);

    let mut fifth = Page::ask(&bob, id).await;
    assert_eq!(fifth.reset().await, StreamResetCode::LimitExceeded);
    let mut theirs = Page::open(&cleo, id).await;
    assert_eq!(theirs.obeys("say mine").await, "say mine");

    // The place of one that is closed is free again.
    pages.pop().expect("a page").close().await;
    pages.push(Page::open(&bob, id).await);
    let last = pages.last_mut().expect("a page");
    assert_eq!(last.obeys("say again").await, "say again");

    // A client that does not name the feature has the streams of before.
    let old = Old::sign_in(&server, 2).await;
    let connection = &old.client.connection;
    let mut others = Vec::new();
    for _ in 1..MAX_BIDI_STREAMS_PER_CONNECTION {
        others.push(raw::Control::open_with_type(connection, 0x01).await);
    }
    let one_more = tokio::time::timeout(SHORTLY, connection.open_bi());
    assert!(one_more.await.is_err(), "there are no more");
    drop(others);
    let mut page = raw::Control::open_with_type(connection, StreamType::Plugin.code()).await;
    let answer = soon(page.recv.read(&mut [0; 16])).await;
    let quinn::ReadError::Reset(code) = answer.expect_err("nothing is told") else {
        panic!("it is reset");
    };
    let code = u64::from(code);
    assert_eq!(code, u64::from(StreamResetCode::NotAllowed.code()));
    assert_eq!(
        MAX_BIDI_STREAMS_WITH_PLUGINS,
        MAX_BIDI_STREAMS_PER_CONNECTION + 4
    );
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_opens_pages_too_fast_is_told_when_to_try_again() {
    let dir = TempDir::new("page-rate");
    let mut limits = as_fast_as_it_goes();
    let budgets = limits.rate_budgets.clone();
    // So slow that no machine opens them slower.
    let slow = RateLimit {
        period: Duration::from_secs(4),
        ..RateLimit::per_second(1, 2)
    };
    limits.rate_budgets = budgets.with(RateClass::OpenPage, slow);
    let server = start(dir.path(), limits);
    let [mut owner, bob, cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    let begin = Instant::now();
    let mut page = loop {
        assert!(begin.elapsed() < LONG, "as many as they like");
        let mut page = Page::ask(&bob, id).await;
        match page.next().await {
            Heard::Time(_) => page.close().await,
            Heard::End(reason) => {
                assert_eq!(reason, PageEndReason::RateLimited);
                break page;
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(page.next().await, Heard::Silence);
    let again = page.end.expect("the end").retry_after_ms;
    assert!((1..=4000).contains(&again), "{again} ms");
    // Somebody else opens one all the same, and so does he then.
    drop(Page::open(&cleo, id).await);
    tokio::time::sleep(Duration::from_millis(again.into())).await;
    drop(Page::open(&bob, id).await);
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Each of these ends the page that does it. Another page of the same
/// connection does not notice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_breaks_a_rule_is_over_and_no_other() {
    let dir = TempDir::new("page-broken");
    let (server, [_owner, bob, cleo], id) = playing(&dir).await;
    let mut other = Page::open(&bob, id).await;
    let mut theirs = Page::open(&cleo, id).await;
    let open = |activity_id, language: &str| {
        ToServer::Open(OpenPage {
            activity_id,
            language: language.to_owned(),
        })
    };
    let long = Bytes::from(vec![b'x'; MAX_PAGE_REQUEST_LEN + 1]);
    for (wrong, why) in [
        (ToServer::Message(long), "longer than a message is"),
        (ToServer::Taken(1), "more than it was sent"),
        (ToServer::Taken(0), "nothing at all"),
        (open(id, "en"), "a second time"),
        (
            ToServer::Picture("no name".repeat(40)),
            "no name of a picture",
        ),
    ] {
        let mut page = Page::open(&bob, id).await;
        page.write(wrong).await.expect("written");
        assert_eq!(page.over().await.0, PageEndReason::Broken, "{why}");
    }
    for (first, why) in [
        (ToServer::Message(Bytes::new()), "a page that is not open"),
        (open(id, ""), "no language"),
        (open(id, &"e".repeat(36)), "a long language"),
    ] {
        let mut page = Page::stream(&bob).await;
        page.write(first).await.expect("written");
        assert_eq!(page.over().await.0, PageEndReason::Broken, "{why}");
    }

    // More at once than may wait to be taken: the plugin gets no more than the
    // burst of a member at once, and 40 a second after that. So many take a
    // minute and a half, and no machine is that slow.
    let mut page = Page::open(&bob, id).await;
    let view = number(&mut page).await;
    for _ in 0..4000 {
        if page.blurt(1).await.is_err() {
            break;
        }
    }
    assert_eq!(page.over().await.0, PageEndReason::Broken);
    assert_eq!(other.obeys("say other").await, "say other");
    assert_eq!(theirs.obeys("say theirs").await, "say theirs");
    let heard = heard_of(&mut theirs, view).await;
    let closed = format!("closed-{view}");
    assert_eq!(heard.iter().filter(|word| **word == closed).count(), 1);
    assert_eq!(heard.last(), Some(&closed));

    // Frames without anything in them, far more than it needs for anything.
    let mut page = Page::open(&bob, id).await;
    let raw = page.send.stream_mut();
    soon(raw.write_all(&[0; 5000])).await.expect("written");
    assert_eq!(page.over().await.0, PageEndReason::Broken);
    // And names without end.
    let mut page = Page::open(&bob, id).await;
    for index in 0..4000 {
        let wants = ToServer::Picture(format!("no {index}"));
        if page.write(wants).await.is_err() {
            break;
        }
    }
    assert_eq!(page.over().await.0, PageEndReason::Broken);
    assert_eq!(other.obeys("say other").await, "say other");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A stream on which nobody asks for a page does not stay, and a frame that no
/// client writes costs the connection, as on every stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_without_a_page_is_reset_and_a_broken_frame_closes_the_connection() {
    let dir = TempDir::new("page-frames");
    let (server, [_owner, bob, cleo], id) = playing(&dir).await;
    let mut silent = Page::stream(&bob).await;
    let begin = Instant::now();
    let next = tokio::time::timeout(LONG, silent.reset()).await;
    assert_eq!(next.expect("in time"), StreamResetCode::Malformed);
    assert!(begin.elapsed() >= Duration::from_secs(9), "it had its time");

    let mut page = Page::open(&bob, id).await;
    let mut theirs = Page::open(&cleo, id).await;
    // A length no frame has.
    let raw = page.send.stream_mut();
    soon(raw.write_all(&[0xff; 8])).await.expect("written");
    let closed = soon(bob.session.connection.closed()).await;
    assert!(
        format!("{closed:?}").contains("ProtocolViolation"),
        "{closed:?}"
    );
    assert_eq!(theirs.obeys("say theirs").await, "say theirs");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// One member does not get twice the pace with two devices, and does not slow
/// down another one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn all_pages_of_a_member_speak_as_fast_as_one() {
    let dir = TempDir::new("page-pace");
    let (server, [_owner, bob, cleo], id) = playing(&dir).await;
    let phone = sign_in(&server, 2, None).await.expect("a member");
    let mut pages = [Page::open(&bob, id).await, Page::open(&phone, id).await];
    let speak = async |page: &mut Page, count: usize| {
        let mut answers = 0;
        for index in 0..count {
            answers += page.tell(&format!("say {index}")).await.len();
        }
        while answers < count {
            page.text().await;
            answers += 1;
        }
    };
    let begin = Instant::now();
    let [one, other] = &mut pages;
    tokio::join!(speak(one, 100), speak(other, 100));
    // 200 messages: 80 at once, and the others 40 a second.
    let took = begin.elapsed();
    assert!(took >= Duration::from_millis(2900), "{took:?}");
    let mut theirs = Page::open(&cleo, id).await;
    let begin = Instant::now();
    assert_eq!(theirs.obeys("say theirs").await, "say theirs");
    assert!(begin.elapsed() < took, "it waited with them");
    soon(server.server.shutdown()).await.expect("stopped");
}
