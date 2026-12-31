//! What lies at plugins that take nothing.

use std::time::Duration;

use parties_proto::limits::PAGE_FRAME_OVERHEAD;
use parties_proto::v2::PageEndReason;
use parties_proto::v2::page_client_frame::Kind as FromClient;
use tokio::time::Instant;

use super::*;
use crate::net::plugins::pages::budget::Budget;
use crate::plugins::PageNews;

const KIB: usize = 1024;
/// What a page may say before the plugin takes it, in messages of the longest.
const A_PAGE: usize = 16;

/// How many get their turn at once.
fn at_once(pace: &Pace) -> usize {
    let now = Instant::now();
    (0..1000).take_while(|_| pace.turn(1) <= now).count()
}

fn plugin(name: &str) -> PluginId {
    PluginId::parse(&format!("org.example.{name}")).expect("an id")
}

fn page_of(plugin: &PluginId, budget: &Arc<Budget>) -> Arc<Page> {
    let page = Page::new(budget);
    page.is_of(plugin);
    page
}

/// Messages that count for 16 KiB each.
fn says(page: &Page, count: usize) {
    for _ in 0..count {
        let data = Bytes::from(vec![1; 16 * KIB - PAGE_FRAME_OVERHEAD]);
        assert!(page.take(Some(FromClient::Message(data))).is_ok());
    }
}

/// What gets to a plugin that takes nothing.
async fn hands_on(way: &Way, page: &Page) -> Vec<Bytes> {
    let mut there = Vec::new();
    let shortly = Duration::from_millis(1);
    while let Ok(Some(data)) = tokio::time::timeout(shortly, way.next(page)).await {
        there.push(data);
    }
    there
}

async fn why_over(page: &Page) -> Option<PageEndReason> {
    tokio::time::timeout(Duration::ZERO, page.ended())
        .await
        .ok()
}

/// Neither another device nor another page gives a member more, nor does it
/// help to go and come again.
#[tokio::test(start_paused = true)]
async fn a_member_is_one_speaker_until_all_is_as_before() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let speakers = Speakers::new();
    let music = plugin("music");
    let (one, other) = (
        speakers.way(UserId(1), &music),
        speakers.way(UserId(1), &plugin("poker")),
    );
    assert_eq!(at_once(&one.speaker.pace), 80);
    assert_eq!(at_once(&other.speaker.pace), 0);
    assert_eq!(at_once(&speakers.speaker(UserId(2)).pace), 80);
    drop((one, other));
    drop(speakers.speaker(UserId(3)));
    assert_eq!(at_once(&speakers.speaker(UserId(1)).pace), 0);
    // Nobody is remembered for ever, and no plugin either.
    tokio::time::advance(Duration::from_secs(60)).await;
    let _fourth = speakers.way(UserId(4), &plugin("chess"));
    let members = speakers.members.lock().expect("the members");
    assert_eq!(members.keys().copied().collect::<Vec<_>>(), [UserId(4)]);
    let plugins = speakers.plugins.lock().expect("the plugins");
    assert_eq!(plugins.keys().collect::<Vec<_>>(), [&plugin("chess")]);
}

/// The plugin hangs, and somebody says as much as they may, goes, and comes
/// again, over and over.
#[tokio::test(start_paused = true)]
async fn who_comes_again_finds_what_they_left_at_a_plugin() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let budget = Arc::new(Budget::new(MAX_PAGES_HELD));
    let speakers = Speakers::new();
    let music = plugin("music");
    let mut there = Vec::new();
    for _ in 0..3 {
        for _ in 0..4 {
            let page = page_of(&music, &budget);
            says(&page, A_PAGE);
            let way = speakers.way(UserId(1), &music);
            there.extend(hands_on(&way, &page).await);
        }
        // Their pages are gone, and nobody else keeps them in mind.
        tokio::time::advance(Duration::from_secs(60)).await;
        drop(speakers.way(UserId(2), &music));
        assert_eq!(there.len() * 16 * KIB, MAX_MEMBER_UNTAKEN);
        assert_eq!(budget.total(), MAX_MEMBER_UNTAKEN, "all of it counts");
    }

    let page = page_of(&music, &budget);
    says(&page, 1);
    let way = speakers.way(UserId(1), &music);
    let long = Duration::from_secs(3600);
    let next = tokio::time::timeout(long, way.next(&page)).await;
    assert!(next.is_err(), "it waits for as long as it takes");
    // Somebody else does not.
    let theirs = page_of(&music, &budget);
    says(&theirs, 1);
    let other = speakers.way(UserId(2), &music);
    assert_eq!(hands_on(&other, &theirs).await.len(), 1);
    there.pop();
    assert_eq!(hands_on(&way, &page).await.len(), 1);
    drop(there);
    assert_eq!(budget.total(), 0);
}

/// Until there is room at the plugin a message is the page's, which can give
/// it up.
#[tokio::test(start_paused = true)]
async fn what_waits_for_room_goes_with_its_page() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let budget = Arc::new(Budget::new(MAX_PAGES_HELD));
    let music = plugin("music");
    let way = Speakers::new().way(UserId(1), &music);
    let all = Arc::clone(&way.speaker.room);
    let _full = all.acquire_many_owned(MAX_MEMBER_UNTAKEN as u32).await;
    let page = page_of(&music, &budget);
    says(&page, 2);
    let mut next = std::pin::pin!(way.next(&page));
    let second = Duration::from_secs(1);
    assert!(tokio::time::timeout(second, &mut next).await.is_err());
    assert_eq!(budget.total(), 32 * KIB);
    page.make_room();
    assert_eq!(budget.total(), 0, "also what was next");
    // The room comes, and there is nothing for it.
    drop(_full);
    assert!(tokio::time::timeout(second, &mut next).await.is_err());
}

/// Hundreds of pages of a plugin that hangs, against one page of another one
/// for which more waits than for any of them.
#[tokio::test(start_paused = true)]
async fn a_plugin_that_hangs_costs_no_other_one_a_page() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let budget = Arc::new(Budget::new(MAX_PAGES_HELD));
    let speakers = Speakers::new();
    let (hangs, plays) = (plugin("hangs"), plugin("plays"));
    let innocent = page_of(&plays, &budget);
    let long = Bytes::from(vec![1; 64 * KIB - PAGE_FRAME_OVERHEAD]);
    for _ in 0..15 {
        innocent.hear(PageNews::Message(long.clone()));
    }
    let (mut there, mut pages) = (Vec::new(), Vec::new());
    for member in 0..70 {
        for _ in 0..4 {
            let page = page_of(&hangs, &budget);
            says(&page, A_PAGE);
            let way = speakers.way(UserId(member), &hangs);
            there.extend(hands_on(&way, &page).await);
            pages.push(page);
        }
    }
    assert_eq!(there.len() * 16 * KIB, MAX_PLUGIN_UNTAKEN);
    assert!(budget.total() <= MAX_PAGES_HELD);
    let mut over = 0;
    for page in &pages {
        over += usize::from(why_over(page).await.is_some());
    }
    assert!(over > 0, "they did not all fit");
    assert_eq!(why_over(&innocent).await, None);

    // Nor does what is said to the other plugin wait for this one.
    says(&innocent, 1);
    let way = speakers.way(UserId(100), &plays);
    assert_eq!(hands_on(&way, &innocent).await.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn all_plugins_together_have_so_much_that_no_page_can_give_up() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let budget = Arc::new(Budget::new(MAX_PAGES_HELD));
    let speakers = Speakers::new();
    let mut there = Vec::new();
    for (index, name) in ["one", "two", "three"].into_iter().enumerate() {
        let hangs = plugin(name);
        for member in 0..16 {
            let way = speakers.way(UserId(100 * index as u64 + member), &hangs);
            for _ in 0..4 {
                let page = page_of(&hangs, &budget);
                says(&page, A_PAGE);
                there.extend(hands_on(&way, &page).await);
            }
        }
    }
    assert_eq!(there.len() * 16 * KIB, MAX_ALL_UNTAKEN);
    assert_eq!(budget.total(), MAX_ALL_UNTAKEN);
}
