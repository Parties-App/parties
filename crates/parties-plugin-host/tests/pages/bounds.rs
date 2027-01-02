//! What a page may take of the processor, of its server part and of whoever
//! looks at it, each at its number and beyond.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use parties_plugin_api::limits::{MAX_PAGE_NODES, MAX_PAGE_TEXT_LEN, PAGE_SOUNDS_A_SECOND};
use parties_plugin_api::page::{Page, PageFault};
use parties_plugin_host::client::{Context, OpenError, PageEnd, PageStart};
use parties_plugin_host::limits::{MAX_HOST_PAGES, MAX_PAGE_FAULTS};
use parties_proto::limits::{
    MAX_PAGE_MESSAGES, MAX_PAGE_REQUEST_LEN, PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE,
};

use crate::sketch::{NOW, Sketch, context, load, new_host, start, text};

#[tokio::test]
async fn a_page_that_breaks_a_rule_leaves_the_one_before() {
    let mut sketch = Sketch::open().await;
    sketch.tell(&format!("draw lines {MAX_PAGE_NODES}"));
    sketch
        .until(|page| page.nodes().len() == MAX_PAGE_NODES)
        .await;
    let before = sketch.page.page().clone();
    let more = MAX_PAGE_NODES + 1;
    sketch.tell(&format!("draw lines {more}"));
    let news = sketch.news().await;
    assert_eq!(news.fault, Some(PageFault::TooManyNodes(more)));
    assert_eq!(news.page, None);
    assert_eq!(sketch.page.page(), &before);
    // It goes on with the next one.
    sketch.tell("draw greeting");
    sketch.until(|page| page.nodes().len() == 3).await;
}

#[tokio::test]
async fn with_so_many_such_pages_it_is_closed() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    let shown = sketch.page.page().clone();
    for _ in 1..MAX_PAGE_FAULTS {
        sketch.tell("draw twins");
        let fault = sketch.news().await.fault.expect("a fault");
        assert!(fault.to_string().contains("twin"), "{fault}");
    }
    // One that is right in between changes nothing about that.
    sketch.tell("draw greeting");
    sketch.ask("time").await;
    sketch.tell("draw twins");
    let end = sketch.ended().await;
    assert!(
        matches!(end, PageEnd::Faults(PageFault::Node { .. })),
        "{end}"
    );
    assert_eq!(sketch.page.page(), &shown);
}

#[tokio::test]
async fn a_page_beyond_every_bound_is_not_even_read() {
    let mut sketch = Sketch::open().await;
    let long = MAX_PAGE_TEXT_LEN / 1000 + 1;
    sketch.tell(&format!("draw long {long}"));
    sketch.news().await;
    while sketch.page.page().nodes().is_empty() {
        sketch.news().await;
    }
    // 4 MB of texts are more than one call hands over.
    sketch.tell("draw long 4000");
    let end = sketch.ended().await;
    assert!(matches!(end, PageEnd::BrokeOff(_)), "{end}");
}

#[tokio::test]
async fn many_changes_are_few_pages() {
    let mut sketch = Sketch::open().await;
    sketch.tell("draw lines 2");
    let pages = |page: &Page| {
        let line = text(page, "1")?;
        line.strip_prefix("line ")?.parse::<u32>().ok()
    };
    sketch.until(|page| pages(page).is_some()).await;
    let before = pages(sketch.page.page()).expect("it was drawn");
    let start = Instant::now();
    // As many changes as go: each wants a page, and each page counts itself.
    while start.elapsed() < Duration::from_millis(500) {
        while sketch.page.message(b"x-draw again").is_ok() {}
        sketch.news().await;
    }
    let took = start.elapsed();
    let count = pages(sketch.page.page()).expect("it was drawn") - before;
    // Thirty a second and the one at once. A slow machine makes fewer.
    let most = took.as_secs_f64() * 30.0 + 2.0;
    assert!(f64::from(count) <= most, "{count} pages in {took:?}");
}

#[tokio::test]
async fn a_message_has_a_length() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    assert_eq!(sketch.ask("heard").await, "context");
    sketch.tell(&format!("send 1 {MAX_PAGE_REQUEST_LEN}"));
    assert_eq!(sketch.message().await.len(), MAX_PAGE_REQUEST_LEN);
    sketch.tell(&format!("send 1 {}", MAX_PAGE_REQUEST_LEN + 1));
    assert_eq!(sketch.ask("heard").await, "sent:1 sent:0");
}

#[tokio::test]
async fn ten_thousand_messages_are_sixty_four() {
    let mut sketch = Sketch::open().await;
    sketch.tell("send 10000 1");
    sketch.settled().await;
    assert_eq!(sketch.unread(), MAX_PAGE_MESSAGES);
}

#[tokio::test]
async fn a_page_that_is_opened_again_has_sent_what_it_has_sent() {
    let host = new_host();
    let code = load(&host).await;
    let first = start(code, "en");
    let (code, sending) = (first.code.clone(), first.sending.clone());
    let mut sketch = Sketch::with(host.open(first).expect("a page"));
    let before = Instant::now();
    sketch.tell("send 64 1");
    sketch.settled().await;
    assert_eq!(sketch.unread(), 64);
    sketch.close().await;
    let mut again = start(code, "en");
    again.sending = sending;
    let mut sketch = Sketch::with(host.open(again).expect("a page"));
    sketch.tell("send 64 1");
    sketch.settled().await;
    let saved_up = before.elapsed().as_secs_f64() * f64::from(PAGE_MESSAGES_A_SECOND);
    let most = f64::from(PAGE_MESSAGES_AT_ONCE) - 64.0 + saved_up;
    let sent = sketch.unread();
    assert!(sent as f64 <= most, "{sent} messages, {most} at most");
}

#[tokio::test]
async fn four_sounds_a_second_and_only_sounds() {
    let mut sketch = Sketch::open().await;
    let start = Instant::now();
    sketch.tell("cue 100 deal.wav");
    sketch.settled().await;
    let count = sketch.sounds.len();
    assert_eq!(sketch.sounds, vec!["deal.wav"; count]);
    // The page knows which were taken.
    assert_eq!(sketch.ask("heard").await, format!("context cued:{count}"));
    let four = PAGE_SOUNDS_A_SECOND as f64;
    let most = four + start.elapsed().as_secs_f64() * four;
    assert!(
        count >= PAGE_SOUNDS_A_SECOND && count as f64 <= most,
        "{count}"
    );
    let mut other = Sketch::open().await;
    for name in ["deal.png", "../deal.wav", "cards/deal.wav"] {
        other.tell(&format!("cue 1 {name}"));
    }
    other.settled().await;
    assert_eq!(other.sounds, ["cards/deal.wav"]);
    assert_eq!(other.ask("heard").await, "context cued:0 cued:0 cued:1");
}

/// One in ten seconds, whether its code runs anew or not.
#[tokio::test]
async fn a_page_nobody_sees_has_one_sound_and_knows_it() {
    let host = new_host();
    let first = start(load(&host).await, "en");
    let (code, sounding) = (first.code.clone(), first.sounding.clone());
    let mut sketch = Sketch::with(host.open(first).expect("a page"));
    let unseen = unseen();
    sketch.page.context(unseen.clone());
    assert_eq!(sketch.ask("heard").await, "context:unseen");
    sketch.tell("cue 3 deal.wav");
    assert_eq!(sketch.ask("heard").await, "cued:1");
    assert_eq!(sketch.sounds, ["deal.wav"]);
    sketch.close().await;
    let again = PageStart {
        context: unseen,
        sounding,
        ..start(code, "en")
    };
    let mut sketch = Sketch::with(host.open(again).expect("a page"));
    sketch.tell("cue 3 deal.wav");
    assert_eq!(sketch.ask("heard").await, "context:unseen cued:0");
    // Whoever comes back hears the rest of it.
    sketch.page.context(context("en"));
    sketch.tell("cue 1 deal.wav");
    assert_eq!(sketch.ask("heard").await, "context cued:1");
}

fn unseen() -> Context {
    Context {
        seen: false,
        ..context("en")
    }
}

/// A tick comes before what waits, so a page that is always woken again while it
/// works never hears that nobody sees it.
#[tokio::test]
async fn a_page_that_never_hears_it_is_unseen_has_one_sound() {
    let host = new_host();
    let begun = Instant::now();
    let mut with_clock = start(load(&host).await, "en");
    with_clock.now = Arc::new(move || begun.elapsed().as_millis() as u64);
    let mut sketch = Sketch::with(host.open(with_clock).expect("a page"));
    // Longer than the 33 ms after which it is woken again.
    sketch.tell("ring 40 deal.wav");
    assert!(sketch.message().await.starts_with("rang "));
    sketch.page.context(unseen());
    let hidden = begun.elapsed();
    let mut taken = 0;
    // A page that is seen has one in six of these at least.
    for _ in 0..40 {
        let said = sketch.message().await;
        let at = said.strip_prefix("rang ").map(|at| at.parse::<u128>());
        let at = at.map(|at| at.expect("a moment"));
        taken += u64::from(at.is_some_and(|at| at > hidden.as_millis()));
    }
    let most = 1 + (begun.elapsed() - hidden).as_secs() / 10;
    assert!(taken <= most, "{taken} sounds, {most} at most");
}

/// What its server part says before that is heard before that.
#[tokio::test]
async fn a_page_that_hears_late_that_it_is_unseen_has_one_sound() {
    let host = new_host();
    let (go, goes) = mpsc::channel::<()>();
    let goes = Mutex::new(goes);
    let mut held = start(load(&host).await, "en");
    // The page stands where it asks for the time until all of it waits.
    held.now = Arc::new(move || {
        let _ = goes.lock().expect("the gate").recv();
        NOW
    });
    let mut sketch = Sketch::with(host.open(held).expect("a page"));
    // It has heard of its place, or the next one would come in that stead.
    sketch.news().await;
    sketch.tell("time");
    for _ in 0..3 {
        sketch.tell("cue 1 deal.wav");
    }
    sketch.page.context(unseen());
    sketch.tell("heard");
    drop(go);
    assert_eq!(sketch.message().await, NOW.to_string());
    let heard = sketch.message().await;
    assert_eq!(heard, "context cued:1 cued:0 cued:0 context:unseen");
    assert_eq!(sketch.sounds, ["deal.wav"]);
}

/// A page that is not seen runs on, and is told so.
#[tokio::test]
async fn a_page_knows_whether_it_is_seen() {
    let mut sketch = Sketch::open().await;
    assert_eq!(sketch.ask("heard").await, "context");
    for (seen, heard) in [(false, "context:unseen"), (true, "context")] {
        sketch.page.context(Context {
            seen,
            ..context("en")
        });
        assert_eq!(sketch.ask("heard").await, heard);
    }
}

#[tokio::test]
async fn a_host_has_so_many_pages_and_a_place_again_for_each_that_is_closed() {
    let host = new_host();
    let code = load(&host).await;
    let open = || host.open(start(code.clone(), "en"));
    let mut pages: Vec<_> = (0..MAX_HOST_PAGES)
        .map(|_| open().expect("a place"))
        .collect();
    assert!(matches!(open(), Err(OpenError::TooMany)));
    Sketch::with(pages.pop().expect("a page")).close().await;
    pages.push(open().expect("the place that is free again"));
    assert!(matches!(open(), Err(OpenError::TooMany)));
    // One that ended by itself has none either, though somebody holds it.
    let mut ended = Sketch::with(pages.pop().expect("a page"));
    ended.tell("x-trap");
    ended.ended().await;
    open().expect("its place");
}
