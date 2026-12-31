//! What pages hold together.

use parties_proto::bytes::Bytes;
use parties_proto::plugins::page::cost;
use parties_proto::v2::PageEndReason;
use parties_proto::v2::page_client_frame::Kind as FromClient;

use super::*;
use crate::net::pace::Pace;
use crate::plugins::PageNews;

const KIB: usize = 1024;

/// So long that it counts for this much.
fn message(cost: usize) -> PageNews {
    PageNews::Message(Bytes::from(vec![1; cost - 64]))
}

/// Why the page is over, if it is.
async fn why_over(page: &Page) -> Option<PageEndReason> {
    tokio::select! {
        biased;
        reason = page.ended() => Some(reason),
        () = tokio::task::yield_now() => None,
    }
}

/// Everything that may go to the client is under way now.
async fn sends(page: &Page) {
    let all = Pace::of_bytes(1 << 30, 1 << 30);
    let going = async { while page.next_for_client(&all).await.encoded_len() > 0 {} };
    let _ = tokio::time::timeout(std::time::Duration::from_millis(1), going).await;
}

#[tokio::test(start_paused = true)]
async fn beyond_the_budget_the_page_that_holds_most_is_over() {
    let budget = Arc::new(Budget::new(100 * KIB));
    let pages: Vec<_> = (0..3).map(|_| Page::new(&budget)).collect();
    for (page, len) in pages.iter().zip([30, 40, 20]) {
        page.hear(message(len * KIB));
    }
    pages[2].hear(message(10 * KIB));
    assert_eq!(budget.total(), 100 * KIB, "to the last byte");
    for page in &pages {
        assert_eq!(why_over(page).await, None);
    }
    // One more, whoever it is for.
    pages[0].hear(message(cost(0)));
    assert_eq!(budget.total(), 60 * KIB + cost(0));
    assert_eq!(why_over(&pages[0]).await, None);
    assert_eq!(why_over(&pages[1]).await, Some(PageEndReason::TooSlow));
    assert_eq!(why_over(&pages[2]).await, None);
    // The one it is for may hold most itself, and then has nothing more.
    pages[0].hear(message(50 * KIB));
    assert_eq!(why_over(&pages[0]).await, Some(PageEndReason::TooSlow));
    assert_eq!(budget.total(), 30 * KIB);
    drop(pages);
    assert_eq!(budget.total(), 0);
}

/// What is on its way to a client is still in the memory after the end of its
/// page. It stays there as long as nobody needs the room.
#[tokio::test(start_paused = true)]
async fn a_page_that_is_over_is_cut_off_only_when_there_is_no_room_at_all() {
    let budget = Arc::new(Budget::new(100 * KIB));
    let (one, other) = (Page::new(&budget), Page::new(&budget));
    one.hear(message(60 * KIB));
    sends(&one).await;
    one.hear(message(10 * KIB));
    other.hear(message(40 * KIB));
    assert_eq!(why_over(&one).await, Some(PageEndReason::TooSlow));
    assert_eq!(budget.total(), 100 * KIB, "it was enough that it is over");
    let cut = async |page: &Page| {
        let now = std::time::Duration::ZERO;
        tokio::time::timeout(now, page.was_cut()).await.is_ok()
    };
    assert!(!cut(&one).await);
    other.hear(message(KIB));
    assert!(cut(&one).await);
    assert_eq!(why_over(&other).await, None);
    assert_eq!(budget.total(), 41 * KIB);
}

/// A page of this plugin, for which this many KiB wait.
fn page_with(budget: &Arc<Budget>, plugin: &str, len: usize) -> Arc<Page> {
    let page = Page::new(budget);
    page.is_of(&PluginId::parse(&format!("org.example.{plugin}")).expect("an id"));
    page.hear(message(len * KIB));
    page
}

/// Many small pages of one plugin hold more than a large one of another.
#[tokio::test(start_paused = true)]
async fn the_plugin_of_which_most_is_held_loses_its_pages_first() {
    let budget = Arc::new(Budget::new(100 * KIB));
    let large = page_with(&budget, "music", 40);
    let small = [20, 25, 15].map(|len| page_with(&budget, "poker", len));
    large.hear(message(KIB));
    assert_eq!(why_over(&large).await, None);
    let over = [why_over(&small[0]).await, why_over(&small[1]).await];
    assert_eq!(over, [None, Some(PageEndReason::TooSlow)]);
    // Now more is held of the other one.
    large.hear(message(25 * KIB));
    assert_eq!(why_over(&large).await, Some(PageEndReason::TooSlow));
    assert_eq!(why_over(&small[0]).await, None);
    assert_eq!(budget.total(), 35 * KIB);
}

/// What lies at a plugin counts for it until it is gone, and not after that.
#[tokio::test(start_paused = true)]
async fn what_a_plugin_did_not_take_counts_for_it() {
    let budget = Arc::new(Budget::new(120 * KIB));
    let poker = page_with(&budget, "poker", 10);
    let mut there = Vec::new();
    for _ in 0..3 {
        let data = Bytes::from(vec![1; 15 * KIB]);
        assert!(poker.take(Some(FromClient::Message(data))).is_ok());
        there.push(poker.hand_over().expect("a message"));
    }
    let music = page_with(&budget, "music", 40);
    music.hear(message(30 * KIB));
    assert_eq!(why_over(&poker).await, Some(PageEndReason::TooSlow));
    assert_eq!(why_over(&music).await, None);

    drop(there);
    let poker = page_with(&budget, "poker", 30);
    music.hear(message(30 * KIB));
    assert_eq!(why_over(&poker).await, None);
    assert_eq!(why_over(&music).await, Some(PageEndReason::TooSlow));
}

/// Nobody makes room for what is dropped at once.
#[tokio::test(start_paused = true)]
async fn what_a_page_will_not_keep_costs_no_other_one() {
    let budget = Arc::new(Budget::new(1010 * KIB));
    let (over, other) = (Page::new(&budget), Page::new(&budget));
    let is_whole = async || {
        assert_eq!(budget.total(), 1000 * KIB);
        assert_eq!(why_over(&other).await, None);
    };
    for _ in 0..20 {
        other.hear(message(50 * KIB));
    }
    // Nothing is told to a page that is over, and nothing is heard of it.
    over.end(PageEndReason::Over);
    over.hear(message(60 * KIB));
    is_whole().await;
    let data = Bytes::from(vec![1; 15 * KIB]);
    assert!(over.take(Some(FromClient::Message(data))).is_ok());
    is_whole().await;
}

/// The same for one that is over because of it.
#[tokio::test(start_paused = true)]
async fn a_message_too_many_ends_its_own_page_and_no_other() {
    let budget = Arc::new(Budget::new(2100 * KIB));
    let pages = [Page::new(&budget), Page::new(&budget)];
    for page in &pages {
        for _ in 0..16 {
            page.hear(message(64 * KIB));
        }
    }
    assert_eq!(budget.total(), 2048 * KIB);
    pages[0].hear(message(64 * KIB));
    assert_eq!(why_over(&pages[0]).await, Some(PageEndReason::TooSlow));
    assert_eq!(why_over(&pages[1]).await, None);
    assert_eq!(budget.total(), 1024 * KIB);
}

/// What the plugins have not taken no page can give up.
#[tokio::test(start_paused = true)]
async fn a_message_counts_until_the_plugin_has_it() {
    let budget = Arc::new(Budget::new(10 * KIB));
    let (one, other) = (Page::new(&budget), Page::new(&budget));
    let says = |page: &Page| {
        let data = Bytes::from(vec![1; 8 * KIB]);
        page.take(Some(FromClient::Message(data)))
    };
    assert!(says(&one).is_ok());
    let waits = one.hand_over().expect("a message");
    assert_eq!(budget.total(), cost(8 * KIB));
    assert_eq!(says(&other), Err(PageEndReason::TooSlow));
    other.hear(message(4 * KIB));
    assert_eq!(why_over(&other).await, Some(PageEndReason::TooSlow));
    assert_eq!(why_over(&one).await, None, "it has nothing to give up");
    drop(one);
    assert_eq!(budget.total(), cost(8 * KIB));
    drop(waits);
    assert_eq!(budget.total(), 0);
    assert!(says(&Page::new(&budget)).is_ok());
}

/// Pages that end each other at the same time wait for nobody.
#[test]
fn many_threads_take_from_one_budget() {
    let budget = Arc::new(Budget::new(256 * KIB));
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let budget = &budget;
            scope.spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .expect("a runtime");
                let _guard = runtime.enter();
                for _ in 0..300 {
                    let pages = [Page::new(budget), Page::new(budget)];
                    for turn in 0..8 {
                        pages[turn % 2].hear(message(20 * KIB));
                        assert!(budget.total() <= 256 * KIB);
                    }
                }
            });
        }
    });
    assert_eq!(budget.total(), 0);
}
