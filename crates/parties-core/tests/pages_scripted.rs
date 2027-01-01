//! Pages of a plugin against a server that is written for it and ends them in
//! every way (`docs/architecture/21-plugins.md` section 6).

#[path = "support/page_server.rs"]
mod page_server;
mod support;

use core::time::Duration;
use std::collections::VecDeque;
use std::time::Instant;

use page_server::*;
use parties_core::limits::MAX_PAGE_ATTEMPTS;
use parties_core::{
    Change, ConnectionState, DisconnectReason, EngineConfig, NotSent, PageEvent, PageOver,
    PageState, ReconnectPolicy, Row,
};
use parties_proto::bytes::Bytes;
use parties_proto::codes::{CloseCode, StreamResetCode};
use parties_proto::limits::{
    MAX_OPEN_PAGES, MAX_PAGE_PICTURES, PAGE_FRAME_OVERHEAD, PAGE_MESSAGES_A_SECOND,
    PAGE_MESSAGES_AT_ONCE, PAGE_WINDOW, RATE_OPEN_PAGE,
};
use parties_proto::v2::page_client_frame::Kind as FromPage;
use parties_proto::v2::{self, PageEndReason, event};
use support::{Client, config, next_changes, quick_reconnect, soon, wait_for};

/// In milliseconds.
const HOUR: u64 = 3_600_000;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_asks_for_its_activity_and_says_what_it_took() {
    let stage = Stage::new(150).await;
    let (mut page, mut side) = stage.asks().await;
    assert_eq!(side.open.activity_id, ACTIVITY);
    assert_eq!(side.open.language, "pt-BR");
    assert_eq!(page.state(), PageState::Opening);
    assert_eq!(page.send(b"early"), Err(NotSent::NotOpen));
    // What a later version says first is passed over.
    assert!(side.sends(None).await);
    side.time(START).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);
    page.send(b"hello").expect("sent");
    let hello = FromPage::Message(Bytes::from_static(b"hello"));
    assert_eq!(side.hears().await, Some(hello));

    // It fills the window, and has room again for what was read.
    let len = PAGE_WINDOW / 4 - PAGE_FRAME_OVERHEAD;
    for _ in 0..4 {
        assert!(side.says(len).await);
    }
    // Nothing is said of what was not read: the next it says is something else.
    page.send(b"still here").expect("sent");
    let still = FromPage::Message(Bytes::from_static(b"still here"));
    assert_eq!(side.hears().await, Some(still));
    for _ in 0..4 {
        assert!(matches!(next(&mut page).await, PageEvent::Message(_)));
    }
    let mut taken = 0;
    while taken < PAGE_WINDOW {
        match side.hears().await {
            Some(FromPage::Taken(more)) => taken += usize::try_from(more).expect("short"),
            other => panic!("how much was taken, and not {other:?}"),
        }
    }
    assert_eq!(taken, PAGE_WINDOW);
    for _ in 0..4 {
        assert!(side.says(len).await);
    }
    for _ in 0..4 {
        assert!(matches!(next(&mut page).await, PageEvent::Message(_)));
    }

    // It is closed: the server hears what came before, and then the end.
    page.send(b"bye").expect("sent");
    drop(page);
    while let Some(said) = side.hears().await {
        let bye = FromPage::Message(Bytes::from_static(b"bye"));
        assert!(
            matches!(&said, FromPage::Taken(_)) || said == bye,
            "{said:?}"
        );
    }
}

/// More pictures than the server may be asked for at once are asked for all the
/// same, without another word of the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_server_is_asked_for_every_picture_a_page_wants() {
    let stage = Stage::new(169).await;
    let (page, mut side) = stage.opens().await;
    let name = |index: usize| index.to_string();
    for turn in 0..2 {
        for index in 0..MAX_PAGE_PICTURES {
            page.ask_picture(&name(index)).expect("asked");
        }
        for index in 0..MAX_PAGE_PICTURES {
            let asked = Some(FromPage::Picture(name(index)));
            assert_eq!(side.hears().await, asked, "{turn}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_end_for_good_is_one_and_nobody_asks_again() {
    let mut stage = Stage::new(154).await;
    for (reason, over) in [
        (PageEndReason::Busy, PageOver::Busy),
        (PageEndReason::Unspecified, PageOver::Busy),
        (PageEndReason::Broken, PageOver::Broken),
        (PageEndReason::NotAllowed, PageOver::NotAllowed),
        (PageEndReason::Over, PageOver::Ended),
        (PageEndReason::NotFound, PageOver::NotFound),
    ] {
        // Before it opened, and after.
        let (mut page, side) = stage.asks().await;
        side.ends(reason, 1).await;
        assert_eq!(next(&mut page).await, PageEvent::Over(over), "{reason:?}");
        let (mut page, side) = stage.opens().await;
        side.ends(reason, 1).await;
        assert_eq!(next(&mut page).await, PageEvent::Over(over), "{reason:?}");
    }
    let (mut page, side) = stage.asks().await;
    side.resets(StreamResetCode::NotAllowed);
    is_over(&mut page, PageOver::NotAllowed).await;
    nobody_asks(&stage).await;
    stage.is_well().await;
}

/// Ends after which a page is asked for again, and later each time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_comes_back_after_any_other_end_and_waits_longer_each_time() {
    let stage = Stage::new(155).await;
    let (mut page, side) = stage.opens().await;
    let id = page.id();
    let mut ended = Instant::now();
    let mut side = Some(side);
    for (turn, least) in [250, 500, 1000].into_iter().enumerate() {
        let had = side.take().expect("a page");
        match turn {
            0 => had.resets(StreamResetCode::Cancelled),
            1 => had.ends(PageEndReason::TooSlow, 0).await,
            _ => had.resets(StreamResetCode::LimitExceeded),
        }
        let mut again = Side::next(&stage.peer).await;
        assert!(ended.elapsed() >= Duration::from_millis(least), "{turn}");
        ended = Instant::now();
        again.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
        side = Some(again);
    }
    // One that says when is asked then, and no sooner.
    ended = Instant::now();
    side.take()
        .expect("a page")
        .ends(PageEndReason::RateLimited, 3000)
        .await;
    let mut again = Side::next(&stage.peer).await;
    assert!(ended.elapsed() >= Duration::from_secs(3));
    // Without a word.
    again.writer.stream_mut().finish().expect("finished");
    drop(again);
    let mut again = Side::next(&stage.peer).await;
    again.time(START).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);
    assert_eq!(page.id(), id);
    page.send(b"here").expect("sent");
    let here = FromPage::Message(Bytes::from_static(b"here"));
    assert_eq!(again.hears().await, Some(here));
}

/// All pages of a session together, whatever connection they are on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pages_say_no_more_in_a_second_than_the_server_takes_of_a_member() {
    let mut stage = Stage::new(162).await;
    let begin = Instant::now();
    let (first, first_side) = stage.opens().await;
    let (second, second_side) = stage.opens().await;
    let mut pages = [first, second];
    let mut sides = vec![first_side, second_side];
    let mut sent = 0;
    for turn in 0..2 {
        if turn > 0 {
            stage.reconnects().await;
            for _ in &pages {
                let mut side = Side::next(&stage.peer).await;
                side.time(START).await;
                sides.push(side);
            }
            for page in &mut pages {
                while next(page).await != PageEvent::Began {}
            }
        }
        for page in &pages {
            while page.send(b"x").is_ok() {
                sent += 1;
            }
        }
        let most = u128::from(PAGE_MESSAGES_AT_ONCE)
            + begin.elapsed().as_millis() * u128::from(PAGE_MESSAGES_A_SECOND) / 1000;
        assert!(sent <= most + 1, "{sent} and not {most}");
    }
}

/// The client keeps to the rate at which pages may be opened by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pages_are_not_asked_for_more_often_than_the_server_takes() {
    let stage = Stage::new(163).await;
    let begin = Instant::now();
    let more = 4;
    for _ in 0..RATE_OPEN_PAGE.burst + more {
        stage.opens().await;
    }
    assert!(begin.elapsed() >= RATE_OPEN_PAGE.interval() * more);
}

/// The server says that the plugin does not run, and the state that it does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_waits_for_its_plugin_and_asks_once_for_every_news() {
    let mut stage = Stage::new(156).await;
    let mut reader = stage.member.reader();
    let (mut page, side) = stage.asks().await;
    let id = page.id();
    side.ends(PageEndReason::NotRunning, 0).await;
    // It asks once by itself.
    let side = Side::next(&stage.peer).await;
    side.ends(PageEndReason::NotRunning, 0).await;
    wait_for(&mut reader, |state| {
        let page = state.plugins.pages.get(id);
        page.is_some_and(|page| page.state == PageState::Waiting)
    })
    .await;
    assert_eq!(page.state(), PageState::Waiting);
    nobody_asks(&stage).await;

    // Nothing of the plugin changed but that it runs again.
    stage.peer.event(runs_again()).await;
    let mut side = Side::next(&stage.peer).await;
    side.time(START).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);

    // It is gone, and then the page is told so: no reason to ask.
    let removed = v2::PluginRemoved {
        plugin_id: MUSIC.to_owned(),
    };
    stage.peer.event(event::Body::PluginRemoved(removed)).await;
    wait_for(&mut reader, |state| state.plugins.running.is_empty()).await;
    side.ends(PageEndReason::Restarted, 0).await;
    wait_for(&mut reader, |state| {
        let page = state.plugins.pages.get(id);
        page.is_some_and(|page| page.state == PageState::Waiting)
    })
    .await;
    nobody_asks(&stage).await;
    stage.peer.event(runs_again()).await;
    let mut side = Side::next(&stage.peer).await;
    side.time(START).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);
}

/// The connection is lost and the session comes back: with the plugin running,
/// with one that does not run yet, and without the activity.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_comes_back_with_the_connection() {
    let mut stage = Stage::new(157).await;
    let (mut page, _side) = stage.opens().await;
    let id = page.id();
    let clock = stage.member.state().plugins.time.clone();
    let shown = clock.now_ms().expect("a time");
    page.send(b"lost").expect("sent");
    let mut changes = stage.member.reader().changes();
    // Its clock is behind the one it had before.
    stage
        .server
        .script(|script| script.ready.party_time_ms = START - HOUR);
    stage.peer.close(CloseCode::ServerShutdown);
    // It is not open any more before the session is back.
    let mut told = Vec::new();
    while !told.contains(&Change::Reset) {
        told.extend(next_changes(&mut changes).await);
    }
    let opening = told.iter().position(|change| {
        let Change::Page(Row::Upserted(_, row)) = change else {
            return false;
        };
        row.state == PageState::Opening
    });
    let back = told.iter().position(|change| *change == Change::Reset);
    assert!(opening.is_some_and(|opening| opening < back.expect("it is back")));
    stage.peer = stage.server.peer().await;
    let mut side = Side::next(&stage.peer).await;
    side.time(START - HOUR).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);
    assert_eq!(page.id(), id);
    // Nothing of before is sent on the new one.
    page.send(b"anew").expect("sent");
    let anew = FromPage::Message(Bytes::from_static(b"anew"));
    assert_eq!(side.hears().await, Some(anew));
    // What the server said before does not count: it stands until the server has
    // caught up, and does not go on from there.
    assert_eq!(clock.now_ms(), Some(shown));
    assert_eq!(stage.member.state().plugins.time, clock);

    stage
        .server
        .script(|script| script.ready.plugins = Vec::new());
    stage.reconnects().await;
    wait_for(&mut stage.member.reader(), |state| {
        let page = state.plugins.pages.get(id);
        page.is_some_and(|page| page.state == PageState::Waiting)
    })
    .await;
    nobody_asks(&stage).await;
    stage.peer.event(runs_again()).await;
    let mut side = Side::next(&stage.peer).await;
    side.time(START).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);

    stage
        .server
        .script(|script| script.ready.activities = Vec::new());
    stage.reconnects().await;
    is_over(&mut page, PageOver::Ended).await;
    nobody_asks(&stage).await;
}

/// The server is started again and again, and its plugin some time after it.
/// None of that is held against the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_comes_back_however_often_its_server_is_started_again() {
    let mut stage = Stage::new(164).await;
    let (mut page, _side) = stage.opens().await;
    let id = page.id();
    stage
        .server
        .script(|script| script.ready.plugins = Vec::new());
    for _ in 0..=MAX_PAGE_ATTEMPTS {
        stage.reconnects().await;
        wait_for(&mut stage.member.reader(), |state| {
            let page = state.plugins.pages.get(id);
            page.is_some_and(|page| page.state == PageState::Waiting)
        })
        .await;
        stage.peer.event(runs_again()).await;
        let mut side = Side::next(&stage.peer).await;
        side.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
    }
}

/// A server that goes away ends the page first, and takes the connection with it
/// before it answers the page that is asked for again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_was_not_answered_before_the_connection_went_lost_no_attempt() {
    let mut stage = Stage::new(170).await;
    let (mut page, mut side) = stage.opens().await;
    for _ in 0..=MAX_PAGE_ATTEMPTS {
        side.ends(PageEndReason::Restarted, 0).await;
        let _unanswered = Side::next(&stage.peer).await;
        stage.reconnects().await;
        side = Side::next(&stage.peer).await;
        side.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
    }
}

/// An attempt that opened was one, whatever became of the connection after: the
/// next wait is longer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_attempt_that_opened_counts_though_its_connection_was_lost() {
    let mut stage = Stage::new(171).await;
    let (mut page, mut side) = stage.opens().await;
    for least in [250, 500, 1000, 2000].map(Duration::from_millis) {
        let ended = Instant::now();
        side.ends(PageEndReason::Restarted, 0).await;
        side = Side::next(&stage.peer).await;
        assert!(ended.elapsed() >= least, "it waits for {least:?}");
        side.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
        stage.reconnects().await;
        side = Side::next(&stage.peer).await;
        side.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
    }
}

/// A server that lets a page open and drops the connection at once is left by
/// the session, and so by the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_drops_every_connection_with_a_page_is_left() {
    let reconnect = ReconnectPolicy {
        flap_window: Duration::from_secs(3600),
        ..quick_reconnect()
    };
    let flaps = reconnect.max_flaps;
    let client = Client::with_config(
        165,
        EngineConfig {
            reconnect,
            ..config()
        },
    );
    let mut stage = Stage::with_client(165, client).await;
    let (mut page, _side) = stage.opens().await;
    for _ in 1..flaps {
        stage.reconnects().await;
        let mut side = Side::next(&stage.peer).await;
        side.time(START).await;
        assert_eq!(next(&mut page).await, PageEvent::Began);
    }
    stage.peer.close(CloseCode::ServerShutdown);
    is_over(&mut page, PageOver::Left).await;
    wait_for(&mut stage.member.reader(), |state| {
        state.connection == ConnectionState::Disconnected(DisconnectReason::Flapping)
    })
    .await;
}

/// Whoever opened a page finds it in the state, and whoever dropped one has
/// room for another, without waiting for anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_in_the_state_when_it_was_opened_and_one_that_was_dropped_makes_room() {
    let stage = Stage::new(166).await;
    let mut pages = VecDeque::new();
    for turn in 0..100 {
        if pages.len() >= usize::try_from(MAX_OPEN_PAGES).expect("few") {
            pages.pop_front();
        }
        let page = soon(stage.member.open_page(ACTIVITY, "en")).await;
        let page = page.unwrap_or_else(|error| panic!("{turn}: {error}"));
        let state = stage.member.state();
        let row = state.plugins.pages.get(page.id()).expect("it is there");
        assert_eq!(row.activity_id, ACTIVITY, "{turn}");
        pages.push_back(page);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_over_when_the_session_does_not_come_back() {
    let mut stage = Stage::new(158).await;
    let (mut page, _side) = stage.opens().await;
    stage.peer.close(CloseCode::Kicked);
    is_over(&mut page, PageOver::Left).await;
    let mut reader = stage.member.reader();
    wait_for(&mut reader, |state| state.plugins.pages.is_empty()).await;

    // The activity ends. Whether the page does is for its stream to say.
    assert!(soon(stage.client.engine.reconnect(stage.member.id())).await);
    stage.peer = stage.server.peer().await;
    wait_for(&mut reader, |state| state.connection.is_connected()).await;
    let (mut page, mut side) = stage.opens().await;
    let ended = v2::ActivityEnded {
        activity_id: ACTIVITY,
        ended_by: 0,
    };
    stage.peer.event(event::Body::ActivityEnded(ended)).await;
    wait_for(&mut reader, |state| state.plugins.activities.is_empty()).await;
    assert!(side.says(1).await);
    assert!(matches!(next(&mut page).await, PageEvent::Message(_)));
    // It is over as soon as there is no stream to ask.
    side.ends(PageEndReason::Restarted, 0).await;
    let side = Side::next(&stage.peer).await;
    side.ends(PageEndReason::NotRunning, 0).await;
    is_over(&mut page, PageOver::Ended).await;
}
