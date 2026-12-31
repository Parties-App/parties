//! Pages of a plugin against a server that breaks every rule there is
//! (`docs/architecture/21-plugins.md` section 6).

#[path = "support/page_server.rs"]
mod page_server;
mod support;

use std::time::Instant;

use page_server::*;
use parties_core::limits::{MAX_PARTY_TIME_MS, PAGE_CLOSE_TIMEOUT, PAGE_OPEN_TIMEOUT};
use parties_core::{NotSent, PageEvent, PageOver, PageState};
use parties_proto::bytes::Bytes;
use parties_proto::codes::CloseCode;
use parties_proto::limits::{
    MAX_OPEN_PAGES, MAX_PAGE_MESSAGES, PAGE_FRAME_OVERHEAD, PAGE_FRAMES_AT_ONCE,
    PAGE_PICTURE_PART_LEN, PAGE_PICTURE_WINDOW, PAGE_WINDOW,
};
use parties_proto::v2::page_client_frame::Kind as FromPage;
use parties_proto::v2::page_server_frame::Kind as ToPage;
use parties_proto::v2::{self, PageCredit, PagePicture, event};
use support::{soon, wait_for};

fn part(name: &str, len: u32, data: usize) -> ToPage {
    ToPage::Picture(PagePicture {
        name: name.to_owned(),
        len,
        data: vec![2; data].into(),
    })
}

/// Everything a server may not say on a page. That page is over, and neither
/// the one beside it nor the session is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_breaks_a_rule_loses_that_page_and_nothing_else() {
    let full = PAGE_WINDOW / 4 - PAGE_FRAME_OVERHEAD;
    let message = |len: usize| Some(ToPage::Message(vec![1; len].into()));
    let taken = |messages| Some(ToPage::Taken(PageCredit { messages, bytes: 1 }));
    let idle = |count: u32| vec![None; usize::try_from(count).expect("few")];
    let long = "x".repeat(129);
    let faults: Vec<(&str, bool, Vec<Option<ToPage>>)> = vec![
        ("more than was taken", false, {
            let mut frames = vec![message(full); 4];
            frames.push(message(0));
            frames
        }),
        ("taken and not sent", false, vec![taken(1)]),
        ("nothing taken", false, vec![taken(0)]),
        ("no such picture begins", true, vec![Some(part("", 5, 5))]),
        ("a longer picture", true, vec![Some(part("card", 4, 5))]),
        ("nothing of a picture", true, vec![Some(part("card", 4, 0))]),
        ("a long name", false, vec![Some(part(&long, 4, 4))]),
        (
            "too many parts",
            false,
            vec![Some(part("card", 500_000, 16_384)); 5],
        ),
        ("frames without end", false, idle(20 * PAGE_FRAMES_AT_ONCE)),
        (
            "times without end",
            false,
            vec![Some(ToPage::PartyTimeMs(START)); 4000],
        ),
    ];
    let mut stage = Stage::new(151).await;
    let (mut beside, mut beside_side) = stage.opens().await;
    for (fault, is_read, frames) in faults {
        let (mut page, mut side) = stage.opens().await;
        for frame in frames {
            if !side.sends(frame).await {
                break;
            }
        }
        // What is read makes room. Only a picture is looked at when it is.
        if !is_read {
            let mut reader = stage.member.reader();
            wait_for(&mut reader, |state| state.plugins.pages.len() == 1).await;
        }
        let over = loop {
            match next(&mut page).await {
                PageEvent::Message(_) => {}
                other => break other,
            }
        };
        assert_eq!(over, PageEvent::Over(PageOver::ServerFault), "{fault}");
        // It ends its side when the reader found out, and gives up the stream
        // when that did not need one.
        assert_eq!(side.is_left().await, !is_read, "{fault}");
        // So many frames as go at once were none too many.
        beside.send(b"here").expect("sent");
        let here = FromPage::Message(Bytes::from_static(b"here"));
        assert_eq!(beside_side.hears().await, Some(here), "{fault}");
        let took = ToPage::Taken(PageCredit {
            messages: 1,
            bytes: 4,
        });
        assert!(beside_side.sends(Some(took)).await);
        assert!(beside_side.says(3).await);
        let said = PageEvent::Message(Bytes::from_static(b"mmm"));
        assert_eq!(next(&mut beside).await, said, "{fault}");
        stage.is_well().await;
    }

    // The most there may be at once, on a page that is open for a while.
    for frame in idle(PAGE_FRAMES_AT_ONCE - 1) {
        assert!(beside_side.sends(frame).await);
    }
    assert!(beside_side.says(1).await);
    let said = PageEvent::Message(Bytes::from_static(b"m"));
    assert_eq!(next(&mut beside).await, said);
}

/// Something else than the time or the end comes first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_begins_with_the_time_or_not_at_all() {
    let stage = Stage::new(152).await;
    let (mut page, mut side) = stage.asks().await;
    assert!(side.says(3).await);
    assert_eq!(
        next(&mut page).await,
        PageEvent::Over(PageOver::ServerFault)
    );
    // And one that never comes to anything.
    let (mut page, mut side) = stage.asks().await;
    for _ in 0..20 * PAGE_FRAMES_AT_ONCE {
        if !side.sends(None).await {
            break;
        }
    }
    assert_eq!(
        next(&mut page).await,
        PageEvent::Over(PageOver::ServerFault)
    );
}

/// A frame that is none, or half of one, is no matter of the page, as on every
/// stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_frame_that_cannot_be_read_ends_the_connection() {
    let too_long: &[u8] = &[3, 0xff, 0xff, 0xff];
    let half: &[u8] = &[9, 1, 2];
    for (seed, bytes) in [(153, too_long), (167, half)] {
        let stage = Stage::new(seed).await;
        let (mut page, mut side) = stage.opens().await;
        let stream = side.writer.stream_mut();
        soon(stream.write_all(bytes)).await.expect("written");
        stream.finish().expect("finished");
        let lost = stage.peer.closed().await;
        let violation =
            parties_transport::ConnectionLost::ClosedByPeer(CloseCode::ProtocolViolation);
        assert_eq!(lost, violation);
        is_over(&mut page, PageOver::Left).await;
    }
}

/// Pictures the page never asked for are taken off the stream and go nowhere.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_sends_pictures_nobody_asked_for_is_not_heard() {
    let stage = Stage::new(168).await;
    let (mut page, mut side) = stage.opens().await;
    page.ask_picture("card").expect("asked");
    let asked = FromPage::Picture("card".to_owned());
    assert_eq!(side.hears().await, Some(asked));
    let reading = tokio::spawn(async move {
        let heard = next(&mut page).await;
        (page, heard)
    });
    // More than there is room for, so what is passed over has to be released.
    let long = PAGE_PICTURE_PART_LEN;
    let mut under_way = 0;
    for index in 0..100 {
        while under_way + long + PAGE_FRAME_OVERHEAD > PAGE_PICTURE_WINDOW {
            let Some(FromPage::Taken(taken)) = side.hears().await else {
                panic!("it says how much was taken");
            };
            under_way -= usize::try_from(taken).expect("short");
        }
        let part = part(
            &format!("{index}"),
            u32::try_from(long).expect("short"),
            long,
        );
        assert!(side.sends(Some(part)).await);
        under_way += long + PAGE_FRAME_OVERHEAD;
    }
    assert!(side.says(1).await);
    let (page, heard) = soon(reading).await.expect("it reads");
    assert_eq!(heard, PageEvent::Message(Bytes::from_static(b"m")));
    assert_eq!(page.state(), PageState::Open);
}

/// A page is written on as fast as its server lets it, and a server that takes
/// nothing holds up the page and nothing else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_pours_and_takes_nothing_holds_up_nothing_else() {
    let mut stage = Stage::new(159).await;
    let (mut page, side) = stage.opens().await;
    for _ in 0..MAX_PAGE_MESSAGES {
        page.send(b"x").expect("sent");
    }
    assert_eq!(page.send(b"x"), Err(NotSent::NoRoom));
    let Side { mut writer, .. } = side;
    let pouring = tokio::spawn(async move {
        // Two thousand at least, and as many more as the test takes.
        for turn in 0_u32.. {
            let message = ToPage::Message(turn.to_be_bytes().to_vec().into());
            let kind = Some(message);
            let frame = v2::PageServerFrame { kind };
            if writer.send(&frame).await.is_err() {
                return turn;
            }
        }
        0
    });
    let reading = tokio::spawn(async move {
        let mut turn = 0_u32;
        while turn < 2000 {
            let message = PageEvent::Message(turn.to_be_bytes().to_vec().into());
            assert_eq!(next(&mut page).await, message);
            turn += 1;
        }
        page
    });
    for _ in 0..20 {
        stage.is_well().await;
    }
    let mut page = soon(reading).await.expect("all of it was read");
    // Nobody reads it now, and the server goes on: that is too much.
    is_over(&mut page, PageOver::ServerFault).await;
    assert!(soon(pouring).await.expect("it ends") >= 2000);
    stage.is_well().await;
}

/// A server that never says whether the page is open, and one that never ends
/// its side of a page that is closed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_says_nothing_is_not_waited_for_for_ever() {
    let stage = Stage::new(161).await;
    let (page, mut silent) = stage.asks().await;
    let mut hanging = Vec::new();
    for _ in 1..MAX_OPEN_PAGES {
        hanging.push(stage.opens().await);
    }
    // They are closed here, and the server keeps them.
    let mut sides: Vec<Side> = hanging.into_iter().map(|(_, side)| side).collect();
    let more = stage.member.open_page(ACTIVITY, "en").await;
    let more = more.expect("there is room for another");
    let begin = Instant::now();
    // One is asked for again, and the other has its turn. The first to come is
    // opened and keeps its place, so the second needs that of a closed one.
    let mut asked = Vec::new();
    for _ in 0..2 {
        let long = PAGE_OPEN_TIMEOUT.max(PAGE_CLOSE_TIMEOUT) * 2;
        let mut side = Side::within(long, &stage.peer).await;
        assert!(begin.elapsed() > PAGE_OPEN_TIMEOUT / 2);
        side.time(START).await;
        asked.push(side);
    }
    for mut page in [page, more] {
        assert_eq!(next(&mut page).await, PageEvent::Began);
    }
    assert!(silent.is_left().await);
    for side in &mut sides {
        // It said that it was closed.
        assert_eq!(side.hears().await, None);
    }
}

/// Times that are none, that jump and that go back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_time_of_the_party_comes_from_everywhere_and_never_goes_back() {
    let mut stage = Stage::new(160).await;
    let clock = stage.member.state().plugins.time.clone();
    let mut shown = clock.now_ms().expect("the snapshot has one");
    assert!(shown >= START);
    let mut later = |clock: &parties_core::PartyClock, least: u64| {
        let now = clock.now_ms().expect("a time");
        assert!(now >= shown.max(least) && now < least + 60_000, "{now}");
        shown = now;
    };
    let hour = 3_600_000;
    let started = v2::ActivityStarted {
        activity: playing().activities.pop().map(|mut activity| {
            activity.id += 1;
            activity
        }),
        party_time_ms: START + hour,
    };
    stage
        .peer
        .event(event::Body::ActivityStarted(started))
        .await;
    let mut reader = stage.member.reader();
    wait_for(&mut reader, |state| {
        state.plugins.activities.contains(ACTIVITY + 1)
    })
    .await;
    later(&clock, START + hour);

    let status = v2::ActivityStatus {
        text: Some(v2::PluginText {
            kind: Some(v2::plugin_text::Kind::Plain("a line".to_owned())),
        }),
        progress: None,
    };
    let updated = v2::ActivityUpdated {
        activity_id: ACTIVITY,
        status: Some(status),
        party_time_ms: START + 2 * hour,
    };
    stage
        .peer
        .event(event::Body::ActivityUpdated(updated))
        .await;
    wait_for(&mut reader, |state| {
        let activity = state.plugins.activities.get(ACTIVITY);
        activity.is_some_and(|activity| activity.status.is_some())
    })
    .await;
    later(&clock, START + 2 * hour);

    let (mut page, mut side) = stage.asks().await;
    side.time(START + 3 * hour).await;
    assert_eq!(next(&mut page).await, PageEvent::Began);
    later(&clock, START + 3 * hour);
    for none in [0, 1, MAX_PARTY_TIME_MS + 1, u64::MAX, START] {
        side.time(none).await;
    }
    side.time(START + 4 * hour).await;
    assert!(side.says(1).await);
    assert!(matches!(next(&mut page).await, PageEvent::Message(_)));
    later(&clock, START + 4 * hour);
}
