//! What becomes of the page of an activity while it is made ready, in the window of
//! a member behind a slow connection.

#![cfg(feature = "live")]

mod activity_seat;
mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::time::Duration;

use activity_seat::{PRESS, Seat, is_all_given_back, plugin, with_notes};
use live_support::{
    Live,
    plugins::install,
    real::TempDir,
    table::{Table, goes_into},
};
use parties_core::EngineConfig;
use parties_testkit::{LinkImpairment, TestPlugin, relay::ImpairedRelay};
use parties_ui::{
    Command,
    commands::ActivityCommand,
    model::{ActivityPage, PageOffer, PageStands},
};

/// So much a page needs that its code is the least of it.
const WEIGHT: usize = 256 * 1024;

/// So slow that the connection lives and the page does not come.
fn crawl() -> LinkImpairment {
    LinkImpairment::impair(0.0, 0, 0, 60_000.0)
}

fn heavy(version: &str, edition: u8) -> TestPlugin {
    plugin(version, edition).with_weight(WEIGHT)
}

fn gets_ready(page: &ActivityPage) -> bool {
    matches!(page.stands, PageStands::GettingReady { .. })
}

/// Jonas behind a relay, in front of the question before the first page. A part
/// that is not there in time does not come.
async fn is_asked(
    table: &Table,
    seed: u8,
    (notes, part_timeout): (&TempDir, Duration),
) -> (ImpairedRelay, Seat) {
    let config = EngineConfig {
        part_timeout,
        ..with_notes(notes.path())
    };
    let (relay, jonas): (_, Live) = table.behind_a_relay(seed, config).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.has("prompt-accept").await;
    (relay, his)
}

/// The party has the plugin and sends nothing of it: that ends, and can be tried
/// again with one press, whenever it comes. Whoever leaves while it is made ready
/// has nothing of it any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_does_not_come_is_given_up_and_one_press_tries_again() {
    let table = Table::start(76, &heavy("1.0.0", 0)).await;
    let notes = TempDir::new("window-slow");
    let (relay, mut his) = is_asked(&table, 78, (&notes, Duration::from_secs(3))).await;
    relay.set_downlink(crawl());
    his.clicks("prompt-accept").await;
    his.reads("Getting Poker ready").await;
    his.has("activity-page-progress").await;
    his.is_over_and_offers("Poker could not be opened", PageOffer::TryAgain)
        .await;

    his.clicks("activity-page-again").await;
    his.page("a page that is made ready", gets_ready).await;
    his.reads("Getting Poker ready").await;
    his.live.dispatch(Command::LeaveRoom);
    his.has_no_page().await;
    is_all_given_back(notes.path()).await;
    goes_into(&his.live, table.room).await;
    his.live.settled().await;
    assert!(his.live.state().activities.page.is_none(), "not by itself");

    his.opens().await;
    his.is_over("Poker could not be opened").await;
    relay.clear();
    his.clicks("activity-page-again").await;
    // That it is over is said no more, and the page comes without another press.
    let goes_on = |page: &ActivityPage| !matches!(page.stands, PageStands::Over(_));
    his.page("a page that is tried again", goes_on).await;
    his.reads("Hello Jonas").await;
    let page = his.is_open().await.number;
    let close = Command::Activities(ActivityCommand::Close(page));
    his.live.dispatch(close);
    his.has_no_page().await;
    is_all_given_back(notes.path()).await;
    table.stop(his.live).await;
}

/// What keeps the session going, and no part of a plugin.
const LITTLE: u64 = WEIGHT as u64 / 4;

/// Jonas said yes, and his page is being made ready when the party gets `other`.
/// The page is over then, and what comes from there on is not `other`.
async fn is_updated(table: &Table, notes: &TempDir, other: &TestPlugin) -> (ImpairedRelay, Seat) {
    let (relay, mut his) = is_asked(table, 91, (notes, Duration::from_secs(60))).await;
    relay.set_downlink(crawl());
    his.clicks("prompt-accept").await;
    his.reads("Getting Poker ready").await;
    his.page("a page that is made ready", gets_ready).await;

    install(&table.owner, other).await;
    // The face of the other comes over the slow link, after the word that it is there.
    his.is_over_and_offers("Poker was updated", PageOffer::OpenIt)
        .await;
    let before = relay.downlink_stats().forwarded_bytes;
    relay.clear();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let came = relay.downlink_stats().forwarded_bytes - before;
    assert!(came < LITTLE, "{came} bytes");
    is_all_given_back(notes.path()).await;
    (relay, his)
}

/// A newer version is the user's to open, also where they have not seen the one
/// before. Only the engine can tell in time: the window hears of the update a
/// moment later, and compares the makers and nothing else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_newer_is_fetched_for_a_page_that_is_made_ready() {
    let table = Table::start(94, &heavy("1.0.0", 0)).await;
    let notes = TempDir::new("window-newer");
    let (_relay, mut his) = is_updated(&table, &notes, &heavy("1.1.0", 1)).await;
    his.clicks("activity-page-again").await;
    his.reads("Hello Jonas").await;
    table.stop(his.live).await;
}

/// The yes was for what one maker made. What the party has from another one
/// meanwhile is neither fetched nor run, and the press that opens it asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_of_another_maker_is_fetched_for_a_page_that_is_made_ready() {
    let table = Table::start(89, &heavy("1.0.0", 0)).await;
    let notes = TempDir::new("window-other-maker");
    let other = heavy("1.1.0", 1).made_by("Somebody Else");
    let (_relay, mut his) = is_updated(&table, &notes, &other).await;
    his.clicks("activity-page-again").await;
    his.reads("Poker was made by Somebody Else").await;
    assert!(!his.window.exists(PRESS));
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    table.stop(his.live).await;
}
