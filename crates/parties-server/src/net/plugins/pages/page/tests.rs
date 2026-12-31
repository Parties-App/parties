//! What waits at a page, with a clock of the test.

use std::time::Duration;

use parties_proto::bytes::Bytes;
use parties_proto::limits::{
    MAX_PAGE_LEN, MAX_PAGE_MESSAGE_LEN, MAX_PAGE_PICTURES, MAX_PAGE_REQUEST_LEN,
    PAGE_FRAME_OVERHEAD, PAGE_PICTURE_PART_LEN, PAGE_WINDOW,
};
use parties_proto::plugins::page::{ArrivedPicture, PictureParts, Took};
use parties_proto::v2::OpenPage;

use super::*;
use crate::net::limits::MAX_PAGES_HELD;

mod any_order;

/// One that is as fast as anybody wants it to be.
fn fast() -> Pace {
    Pace::of_bytes(1 << 30, 1 << 30)
}

fn budget() -> Arc<Budget> {
    Arc::new(Budget::new(MAX_PAGES_HELD))
}

fn new_page() -> Arc<Page> {
    Page::new(&budget())
}

fn message(len: usize) -> PageNews {
    PageNews::Message(Bytes::from(vec![1; len]))
}

fn picture(name: &str, len: usize) -> PageNews {
    let picture = (len > 0).then(|| Bytes::from(vec![2; len]));
    PageNews::Picture(name.to_owned(), picture)
}

/// Asks for a picture as a client does.
fn ask(page: &Page, name: &str) {
    let asked = page.take(Some(FromClient::Picture(name.to_owned())));
    assert_eq!(asked, Ok(Asked::Picture(name.to_owned())));
}

/// What goes to the client next, if anything does now.
async fn next(page: &Page) -> Option<ToClient> {
    let all = fast();
    tokio::select! {
        biased;
        next = page.next_for_client(&all) => Some(next),
        () = tokio::time::sleep(Duration::from_millis(1)) => None,
    }
}

/// Waits for the end, for longer than anything may wait for its client.
async fn ended(page: &Page) -> PageEndReason {
    let end = tokio::time::timeout(2 * MAX_PAGE_DELAY, page.ended()).await;
    end.expect("it is over in time")
}

/// Whether the page is over, and why.
fn why_over(page: &Page) -> Option<PageEndReason> {
    page.state().end
}

#[tokio::test(start_paused = true)]
async fn a_client_that_takes_nothing_gets_no_more_than_the_window() {
    let page = new_page();
    let mut sent = 0;
    for _ in 0..12 {
        page.hear(message(MAX_PAGE_MESSAGE_LEN));
    }
    while let Some(ToClient::Message(data)) = next(&page).await {
        sent += cost(data.len());
    }
    assert!(sent <= PAGE_WINDOW && sent + cost(MAX_PAGE_MESSAGE_LEN) > PAGE_WINDOW);
    assert_eq!(why_over(&page), None);
    // It takes one, and gets one.
    let one = u32::try_from(cost(MAX_PAGE_MESSAGE_LEN)).expect("a small one");
    assert_eq!(page.take(Some(FromClient::Taken(one))), Ok(Asked::Nothing));
    assert!(matches!(next(&page).await, Some(ToClient::Message(_))));
    assert_eq!(next(&page).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_page_for_which_too_much_waits_is_over() {
    let page = new_page();
    // Small ones count with what is around them.
    let most = MAX_PAGE_WAITING / PAGE_FRAME_OVERHEAD;
    for _ in 0..most {
        page.hear(message(0));
    }
    assert_eq!(why_over(&page), None);
    page.hear(message(0));
    assert_eq!(ended(&page).await, PageEndReason::TooSlow);
    // Nothing of it is kept, and nothing more comes.
    page.hear(message(0));
    assert!(page.state().messages.is_empty());
    assert_eq!(page.last_frames(None), []);
}

/// A plugin that says at once what it may ends no page, whatever becomes of its
/// client meanwhile.
#[tokio::test(start_paused = true)]
async fn what_a_plugin_may_say_at_once_waits_for_a_page_that_gets_nothing_yet() {
    let page = new_page();
    let mut said = 0;
    while said <= usize::try_from(PAGE_LEN_AT_ONCE).expect("a small number") {
        page.hear(message(MAX_PAGE_MESSAGE_LEN));
        said += cost(MAX_PAGE_MESSAGE_LEN);
    }
    // With the pace of the page while nothing goes out for so long.
    for _ in 0..5 {
        tokio::time::advance(Duration::from_millis(500)).await;
        page.hear(message(MAX_PAGE_MESSAGE_LEN));
    }
    assert_eq!(why_over(&page), None);
}

/// What a page gets in some time when it takes everything at once.
async fn heard_in(page: &Page, time: Duration) -> (usize, usize) {
    let all = fast();
    let (mut said, mut shown) = (0, 0);
    let _ = tokio::time::timeout(time, async {
        loop {
            let cost = match page.next_for_client(&all).await {
                ToClient::Message(data) => {
                    let cost = cost(data.len());
                    said += cost;
                    cost
                }
                ToClient::Picture(part) => {
                    let cost = cost(part.data.len());
                    shown += cost;
                    cost
                }
                other => panic!("nobody said {other:?}"),
            };
            page.state()
                .under_way
                .take(cost.try_into().expect("a frame"))
                .expect("it was sent");
        }
    })
    .await;
    (said, shown)
}

/// What is beyond the pace of a page waits for that page, and a picture comes
/// in the meantime.
#[tokio::test(start_paused = true)]
async fn a_page_gets_so_much_at_once_and_then_so_much_a_second() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let page = new_page();
    ask(&page, "cover");
    page.hear(picture("cover", 100_000));
    let len = 16 * 1024 - PAGE_FRAME_OVERHEAD;
    for _ in 0..60 {
        page.hear(message(len));
    }
    let (said, shown) = heard_in(&page, Duration::from_millis(1)).await;
    // Half a mebibyte, and the one that takes the last of it.
    assert_eq!(said, 33 * 16 * 1024);
    assert_eq!(shown, 100_000 + 7 * PAGE_FRAME_OVERHEAD);
    let (said, _) = heard_in(&page, Duration::from_millis(1001)).await;
    assert_eq!(said, 8 * 16 * 1024, "eight in a second");
    let (said, _) = heard_in(&page, Duration::from_secs(60)).await;
    assert_eq!(said, 19 * 16 * 1024, "nothing is lost");
}

/// Another message may have waited for longer than what is written now.
#[tokio::test(start_paused = true)]
async fn what_is_written_has_no_more_time_than_what_waits_behind_it() {
    let page = new_page();
    assert_eq!(page.write_by(), Instant::now() + MAX_PAGE_DELAY);
    page.hear(message(1));
    let late_at = Instant::now() + MAX_PAGE_DELAY;
    tokio::time::advance(Duration::from_secs(10)).await;
    page.hear(message(1));
    assert_eq!(page.write_by(), late_at);
}

/// It ends itself for the next part of its picture, and then needs none.
#[tokio::test(start_paused = true)]
async fn a_page_that_made_room_for_itself_holds_nothing() {
    let len = PAGE_PICTURE_PART_LEN;
    let budget = Arc::new(Budget::new(2 * cost(len)));
    let page = Page::new(&budget);
    for _ in 0..2 {
        let data = Bytes::from(vec![1; len]);
        assert!(page.take(Some(FromClient::Message(data))).is_ok());
    }
    ask(&page, "cover");
    page.hear(picture("cover", len));
    assert_eq!(next(&page).await, None);
    assert_eq!(why_over(&page), Some(PageEndReason::TooSlow));
    assert_eq!(budget.total(), 0);
}

/// The pictures of all pages have one pace beside that of each page.
#[tokio::test(start_paused = true)]
async fn many_pages_share_what_the_server_spends_on_pictures() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let clock = crate::plugins::PartyClock::start(crate::net::wall_clock());
    let all = super::super::AllPages::new(clock, MAX_PAGES_HELD);
    let begin = Instant::now();
    let mut last = begin;
    for _ in 0..20 {
        let page = new_page();
        ask(&page, "cover");
        page.hear(picture("cover", 500_000));
        while page.state().sending.is_some() || !page.state().due.is_empty() {
            let part = page.next_for_client(&all.pictures).await;
            let ToClient::Picture(part) = part else {
                panic!("only pictures");
            };
            let taken = cost(part.data.len()).try_into().expect("a part");
            page.state().under_way.take(taken).expect("it was sent");
        }
        last = Instant::now();
    }
    // Ten megabytes: four mebibytes at once, and as much a second.
    let took = (last - begin).as_secs_f64();
    assert!((1.3..1.5).contains(&took), "{took}");
}

#[tokio::test(start_paused = true)]
async fn a_page_for_which_something_waits_too_long_is_over() {
    let page = new_page();
    for _ in 0..5 {
        page.hear(message(MAX_PAGE_MESSAGE_LEN));
    }
    let begin = Instant::now();
    let all = fast();
    let ended = tokio::select! {
        biased;
        reason = page.ended() => reason,
        () = async { loop { page.next_for_client(&all).await; } } => unreachable!("for ever"),
    };
    assert_eq!(ended, PageEndReason::TooSlow);
    assert_eq!(begin.elapsed(), MAX_PAGE_DELAY);
}

#[tokio::test(start_paused = true)]
async fn credit_goes_before_messages_and_those_before_pictures() {
    let page = new_page();
    ask(&page, "cover");
    page.hear(picture("cover", 3 * PAGE_PICTURE_PART_LEN));
    let first = next(&page).await;
    assert!(matches!(first, Some(ToClient::Picture(part)) if part.name == "cover"));
    for _ in 0..2 {
        let sent = page.take(Some(FromClient::Message(Bytes::from_static(b"four"))));
        assert_eq!(sent, Ok(Asked::Nothing));
        page.hear(PageNews::Taken(4));
    }
    page.hear(message(7));
    // Both together.
    let credit = PageCredit {
        messages: 2,
        bytes: 8,
    };
    assert_eq!(next(&page).await, Some(ToClient::Taken(credit)));
    assert!(matches!(next(&page).await, Some(ToClient::Message(data)) if data.len() == 7));
    let rest = next(&page).await;
    assert!(matches!(rest, Some(ToClient::Picture(part)) if part.name.is_empty()));
}

/// Takes pictures as a client does until there is nothing more.
async fn pictures(page: &Page) -> Vec<ArrivedPicture> {
    let (mut parts, mut took) = (PictureParts::default(), Took::default());
    let mut arrived = Vec::new();
    while let Some(next) = next(page).await {
        let ToClient::Picture(part) = next else {
            panic!("a picture, not {next:?}");
        };
        if let Some(taken) = took.take(cost(part.data.len())) {
            assert_eq!(
                page.take(Some(FromClient::Taken(taken))),
                Ok(Asked::Nothing)
            );
        }
        arrived.extend(parts.add(&part).expect("a part of a picture"));
    }
    arrived
}

fn names(arrived: &[ArrivedPicture]) -> Vec<(&str, usize)> {
    let len = |one: &ArrivedPicture| one.file.as_ref().map_or(0, Bytes::len);
    arrived.iter().map(|one| (&*one.name, len(one))).collect()
}

#[tokio::test(start_paused = true)]
async fn a_page_hears_of_the_pictures_it_asked_for() {
    let page = new_page();
    page.hear(picture("other", 10));
    assert_eq!(next(&page).await, None);
    ask(&page, "cover");
    page.hear(picture("cover", 0));
    page.hear(picture("other", 10));
    assert_eq!(names(&pictures(&page).await), [("cover", 0)]);
    // Then it is there, another one, and gone.
    page.hear(picture("cover", 200_000));
    assert_eq!(names(&pictures(&page).await), [("cover", 200_000)]);
    page.hear(picture("cover", 5));
    page.hear(picture("cover", 6));
    assert_eq!(names(&pictures(&page).await), [("cover", 6)]);
    page.hear(picture("cover", 0));
    assert_eq!(names(&pictures(&page).await), [("cover", 0)]);
}

/// Else each page would keep pictures the plugin has replaced long ago.
#[tokio::test(start_paused = true)]
async fn a_picture_that_is_replaced_on_its_way_is_given_up() {
    let page = new_page();
    ask(&page, "cover");
    page.hear(picture("cover", 300_000));
    assert!(next(&page).await.is_some());
    page.hear(picture("cover", 40_000));
    assert!(page.state().sending.is_none());
    let mut parts = PictureParts::default();
    let mut arrived = None;
    while let Some(ToClient::Picture(part)) = next(&page).await {
        arrived = parts.add(&part).expect("a part");
    }
    assert_eq!(arrived.and_then(|one| one.file).expect("one").len(), 40_000);
}

#[tokio::test(start_paused = true)]
async fn a_page_hears_of_so_many_pictures_those_it_asked_for_last() {
    let page = new_page();
    for index in 0..=MAX_PAGE_PICTURES {
        ask(&page, &format!("p{index}"));
        page.hear(picture(&format!("p{index}"), 1));
    }
    let counts = |state: &State| (state.wanted.len(), state.due.len());
    assert_eq!(counts(&page.state()), (64, 64));
    ask(&page, "p1");
    ask(&page, "new");
    page.hear(picture("p1", 9));
    page.hear(picture("p0", 9));
    page.hear(picture("p2", 9));
    let arrived = pictures(&page).await;
    let nine: Vec<_> = names(&arrived);
    let nine = nine.iter().filter(|(_, len)| *len == 9);
    assert_eq!(nine.collect::<Vec<_>>(), [&("p1", 9)]);
}

/// The plugin may have replaced it long ago, and then only this page has it.
#[tokio::test(start_paused = true)]
async fn a_picture_that_is_forgotten_on_its_way_is_given_up() {
    let page = new_page();
    ask(&page, "cover");
    page.hear(picture("cover", 300_000));
    assert!(next(&page).await.is_some());
    for index in 0..MAX_PAGE_PICTURES {
        assert!(page.state().sending.is_some());
        ask(&page, &format!("p{index}"));
    }
    assert!(page.state().sending.is_none());
}

#[tokio::test(start_paused = true)]
async fn pictures_come_as_fast_as_they_may() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let page = new_page();
    let all = fast();
    let begin = Instant::now();
    let mut sent = 0;
    while begin.elapsed() < Duration::from_secs(10) {
        ask(&page, "cover");
        page.hear(picture("cover", 100_000));
        assert!(sent < 100_000_000, "it is never held up");
        while page.state().sending.is_some() || !page.state().due.is_empty() {
            let ToClient::Picture(part) = page.next_for_client(&all).await else {
                panic!("only pictures");
            };
            let cost = cost(part.data.len());
            sent += cost;
            let taken = u32::try_from(cost).expect("a part");
            assert!(page.take(Some(FromClient::Taken(taken))).is_ok());
        }
    }
    let most = PICTURE_LEN_AT_ONCE + 10 * PICTURE_LEN_A_SECOND;
    let most = usize::try_from(most).expect("a small number");
    assert!(sent.abs_diff(most) < 200_000, "{sent} of {most}");
}

#[tokio::test(start_paused = true)]
async fn a_client_that_breaks_a_rule_is_found_out() {
    let broken = Err(PageEndReason::Broken);
    let open = FromClient::Open(OpenPage::default());
    let long = Bytes::from(vec![0; MAX_PAGE_REQUEST_LEN + 1]);
    for frame in [
        open,
        FromClient::Message(long),
        FromClient::Taken(1),
        FromClient::Taken(0),
        FromClient::Picture(String::new()),
    ] {
        assert_eq!(new_page().take(Some(frame.clone())), broken, "{frame:?}");
    }
    let page = new_page();
    let largest = || {
        Some(FromClient::Message(Bytes::from(vec![
            0;
            MAX_PAGE_REQUEST_LEN
        ])))
    };
    for _ in 0..MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN {
        assert_eq!(page.take(largest()), Ok(Asked::Nothing));
    }
    assert_eq!(page.take(largest()), broken);
}

/// Neither frames that hold nothing nor names without end are for free.
#[tokio::test(start_paused = true)]
async fn a_client_sends_so_many_frames_of_every_kind_and_no_more() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let kinds = [
        // What it does not know is of a newer client.
        (200, 50, None),
        (200, 50, Some(FromClient::Taken(1))),
        (256, 40, Some(FromClient::Picture("cover".to_owned()))),
    ];
    for (at_once, a_second, frame) in kinds {
        let page = new_page();
        page.state().under_way.send(10_000);
        for number in 0..at_once {
            assert!(page.take(frame.clone()).is_ok(), "{number} of {frame:?}");
        }
        tokio::time::advance(Duration::from_millis(1001)).await;
        for number in 0..a_second {
            assert!(page.take(frame.clone()).is_ok(), "{number} of {frame:?}");
        }
        assert_eq!(page.take(frame.clone()), Err(PageEndReason::Broken));
    }
}

/// A message is a piece of what was read from the stream, which is far longer
/// than a short message.
#[tokio::test(start_paused = true)]
async fn a_message_keeps_nothing_of_what_was_read_with_it() {
    let budget = budget();
    let page = Page::new(&budget);
    let read = Bytes::from(vec![1; 16 * 1024]);
    let sent = page.take(Some(FromClient::Message(read.slice(5..6))));
    assert_eq!(sent, Ok(Asked::Nothing));
    assert!(read.is_unique(), "nobody else has it");
    assert_eq!(budget.total(), cost(1));
}

#[tokio::test(start_paused = true)]
async fn what_a_client_sent_before_it_fell_silent_is_for_the_plugin() {
    let page = new_page();
    for text in ["one", "two"] {
        let sent = page.take(Some(FromClient::Message(text.into())));
        assert_eq!(sent, Ok(Asked::Nothing));
    }
    page.is_silent();
    for text in ["one", "two"] {
        assert_eq!(page.next_for_plugin().await, Some(cost(3)));
        let next = page.hand_over().expect("a message");
        assert_eq!(next.data, text.as_bytes());
    }
    assert_eq!(page.next_for_plugin().await, None);
}

#[tokio::test(start_paused = true)]
async fn the_last_words_of_a_plugin_come_before_the_end() {
    let page = new_page();
    for _ in 0..5 {
        page.hear(message(MAX_PAGE_MESSAGE_LEN));
    }
    page.hear(PageNews::Ended(PageEndReason::Over));
    page.end(PageEndReason::TooSlow);
    page.hear(message(1));
    let end = ended(&page).await;
    assert_eq!(end, PageEndReason::Over, "the first counts");
    // As far as there is room, and nothing out of order.
    let last = page.last_frames(Some(end));
    let [
        ToClient::Message(_),
        ToClient::Message(_),
        ToClient::Message(_),
        ToClient::End(end),
    ] = &last[..]
    else {
        panic!("three messages and the end, and not {} frames", last.len());
    };
    assert_eq!(end.reason(), PageEndReason::Over);
    assert_eq!(page.last_frames(None), []);

    let page = new_page();
    page.hear(message(1));
    page.end(PageEndReason::Broken);
    assert_eq!(page.last_frames(None), []);
}
