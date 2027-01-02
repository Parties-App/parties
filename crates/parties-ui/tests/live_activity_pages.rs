//! The page of an activity in the windows of two members, run by the engine of
//! each, against `plugins/escape` and `plugins/sketch` on the real server: what
//! opens it, what somebody does on it, and everything that can become of it.

#![cfg(feature = "live")]

mod activity_seat;
mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::time::{Duration, Instant};

use activity_seat::{PRESS, Seat, is_all_given_back, plugin, tells, texts, with_notes};
use common::Harness;
use live_support::{
    Live,
    plugins::install,
    real::TempDir,
    soon,
    table::{CUT, POKER, Table, has_right},
    video::{assert_moving, decoded, numbers_on_show, share},
};
use parties_perm::Permissions;
use parties_plugin_api::page::Action;
use parties_proto::v2;
use parties_ui::{
    Command,
    commands::ActivityCommand,
    model::{ActivityPage, PageOffer, PageStands, StreamName, StreamSource},
};

/// A page hears of another size so often at most.
const CONTEXT_EVERY: Duration = Duration::from_millis(100);
/// How many sizes a window has one after the other.
const SIZES: u32 = 60;
/// The smallest window, which has room for a page or for pictures.
const SMALL: (u32, u32) = (1020, 640);
const FIELD: &str = "in page:field:chat-field";

/// Jonas starts it, which opens it for him; Mila comes by its line. Each sees what
/// the other does, and who ended it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_members_play_on_the_page_of_what_one_of_them_started() {
    let (mut table, jonas, _) = Table::with_jonas(61, &plugin("1.0.0", 0)).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    // Nobody asked the plugin for anything yet: it is in the question only.
    his.reads("Poker was made by Example Games").await;
    assert!(his.live.state().activities.page.is_none());
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;

    let mila = std::mem::replace(&mut table.mila, Live::start().await);
    let mut hers = Seat::at(mila);
    hers.opens_first().await;
    hers.reads("Hello Mila").await;

    let (jonas, mila) = (his.user(), hers.user());
    his.clicks(PRESS).await;
    hers.reads(&format!("{jonas} pressed press")).await;
    hers.clicks(PRESS).await;
    his.reads(&format!("{mila} pressed press")).await;

    // What is written reaches the plugin, and is in no state of the window.
    tells(&table, &his, "draw table field:chat").await;
    his.has(FIELD).await;
    his.window.click(FIELD);
    for letter in ["h", "i"] {
        his.window.key(letter);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    tells(&table, &his, "show").await;
    his.reads("typed:field:chat:hi").await;
    assert!(!format!("{:?}", his.live.state()).contains("\"hi\""));

    hers.clicks("activity-page-end").await;
    his.is_over("Mila ended Poker").await;
    hers.has_no_page().await;
    assert!(his.live.state().toasts.is_empty(), "it is said once");
    his.clicks("activity-page-leave").await;
    his.has_no_page().await;

    // The next one asks nothing, also in another session of the same user.
    his.starts().await;
    his.reads("Hello Jonas").await;
    hers.live.core.stop().await;
    table.stop(his.live).await;
}

/// A newer version is opened when the user wants it, and a page of a plugin that
/// was turned off, or that they may not use any more, is over.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_party_changes_is_said_in_the_frame() {
    let table = Table::start(64, &plugin("1.0.0", 0)).await;
    let notes = TempDir::new("window-notes");
    let (_relay, jonas) = table.behind_a_relay(66, with_notes(notes.path())).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;

    install(&table.owner, &plugin("1.1.0", 1)).await;
    his.is_over_and_offers("Poker was updated", PageOffer::OpenIt)
        .await;
    is_all_given_back(notes.path()).await;
    his.clicks("activity-page-again").await;
    his.reads("Hello Jonas").await;
    his.clicks(PRESS).await;
    his.reads(&format!("{} pressed press", his.user())).await;

    let role = table.owner.state().everyone_role_id;
    let right = Permissions::USE_ACTIVITIES;
    has_right(&table, role, table.room.0, right, false).await;
    let no_more = "You cannot open this here any more";
    his.is_over_and_offers(no_more, PageOffer::Close).await;
    is_all_given_back(notes.path()).await;
    has_right(&table, role, table.room.0, right, true).await;
    his.opens().await;
    his.reads("Hello Jonas").await;

    let off = v2::EnablePlugin {
        plugin_id: POKER.to_owned(),
        enabled: false,
    };
    soon(table.owner.request(off)).await.expect("turned off");
    his.is_over_and_offers("Poker is over", PageOffer::Close)
        .await;
    is_all_given_back(notes.path()).await;
    table.stop(his.live).await;
}

/// The code of a page that hangs is closed for whoever has it, and "Open again"
/// opens it. So does the server part that fails once; the second time within a
/// minute nobody waits for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_fails_is_closed_and_opens_again() {
    let table = Table::start(68, &plugin("1.0.0", 0)).await;
    let notes = TempDir::new("window-faults");
    let (_relay, jonas) = table.behind_a_relay(70, with_notes(notes.path())).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    for (does, says) in [
        ("x-loop", "Poker stopped answering"),
        ("x-trap", "Poker was closed"),
    ] {
        tells(&table, &his, does).await;
        his.is_over_and_offers(says, PageOffer::OpenAgain).await;
        is_all_given_back(notes.path()).await;
        his.clicks("activity-page-again").await;
        his.reads("Hello Jonas").await;
    }

    his.clicks(PRESS).await;
    his.reads("pressed press").await;
    for is_second in [false, true] {
        table.fails().await;
        if is_second {
            his.is_over("Poker stopped answering").await;
        } else {
            // The party says that its plugin does not run and the activity stays.
            let starts = |page: &ActivityPage| page.stands == PageStands::StartingAgain;
            his.page("a page whose plugin starts again", starts).await;
            his.reads("Starting again.").await;
            // It is a new one, which knows nothing of the press.
            let anew = |window: &mut Harness| {
                let texts = texts(window);
                texts.iter().any(|text| text == "Hello Jonas")
                    && !texts.iter().any(|text| text.contains("pressed"))
            };
            his.draws("the page anew", anew).await;
            his.is_open().await;
        }
    }
    is_all_given_back(notes.path()).await;
    table.stop(his.live).await;
}

/// What was drawn stays, dimmed and without presses, and goes on when the session
/// is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_waits_for_its_party() {
    let table = Table::start(72, &plugin("1.0.0", 0)).await;
    let (relay, jonas) = table.jonas_behind_a_relay(74).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    let number = his.is_open().await.number;
    for _ in 0..2 {
        relay.set_both(CUT);
        let lost = |page: &ActivityPage| page.stands == PageStands::Lost;
        his.page("a page without its party", lost).await;
        his.reads("Hello Jonas").await;
        let at = his.window.bounds(PRESS);
        his.window.click_at((at.0 + at.2 / 2.0, at.1 + at.3 / 2.0));
        relay.clear();
        assert_eq!(his.is_open().await.number, number, "it is the same page");
        let fresh = |window: &mut Harness| {
            let texts = texts(window);
            texts.iter().any(|text| text == "Hello Jonas")
                && !texts.iter().any(|text| text.contains("pressed"))
        };
        his.draws("the page anew", fresh).await;
        // It takes presses again, and the one meanwhile went nowhere.
        his.clicks(PRESS).await;
        his.reads("pressed press").await;
    }
    table.stop(his.live).await;
}

/// More often than a session may have pages: each gives its place back, however it
/// went.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_page_gives_its_place_back() {
    let (table, jonas, _) = Table::with_jonas(80, &plugin("1.0.0", 0)).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    let mut last = None;
    for turn in 0..parties_core::limits::MAX_OPEN_PAGES + 2 {
        if turn % 3 != 1 {
            his.reads("Hello Jonas").await;
        }
        let number = his.page("a page", |_| true).await.number;
        let close = ActivityCommand::Close(number);
        his.live.dispatch(Command::Activities(close));
        his.has_no_page().await;
        let board = his.live.model.page_board(number);
        assert!(board.is_none(), "what drew it goes with it");
        last = Some(number);
        his.opens().await;
    }
    his.reads("Hello Jonas").await;
    his.is_open().await;
    // What is done on a page is for that page, and not for the one in its place.
    his.live.dispatch(Command::Activities(ActivityCommand::Act {
        page: last.expect("there was one"),
        action: Action::Pressed("press".to_owned()),
    }));
    his.live.settled().await;
    tells(&table, &his, "show").await;
    his.reads("context").await;
    assert!(!texts(&his.window).iter().any(|text| text.contains("press")));
    table.stop(his.live).await;
}

/// A page that was put into its line runs on, and nobody draws it. What happened
/// on it meanwhile is there when it is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_out_of_sight_runs_on_and_is_right_when_it_is_back() {
    let (mut table, jonas, _) = Table::with_jonas(83, &plugin("1.0.0", 0)).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    let mila = std::mem::replace(&mut table.mila, Live::start().await);
    let mut hers = Seat::at(mila);
    hers.opens_first().await;
    let number = hers.is_open().await.number;

    hers.window.key("Escape");
    let away = |page: &ActivityPage| !page.on_canvas;
    hers.page("a page in its line", away).await;
    his.clicks(PRESS).await;
    let pressed = format!("{} pressed press", his.user());
    his.reads(&pressed).await;
    assert!(!hers.window.exists("activity-page"));
    hers.opens().await;
    hers.reads(&pressed).await;
    assert_eq!(hers.is_open().await.number, number, "it is the same page");

    hers.live.core.stop().await;
    table.stop(his.live).await;
}

/// A stream that is watched lies beside the page, and each goes on while the other is
/// pressed, closed or has the room there is. What is not drawn is not received.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_and_a_stream_go_on_beside_each_other() {
    let (table, jonas, _) = Table::with_jonas(89, &plugin("1.0.0", 0)).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    let number = his.is_open().await.number;

    share(&table.mila, StreamSource::Screen).await;
    let screen = (table.mila.state().me.user, StreamSource::Screen);
    his.clicks(&format!("strip-stream-{}-screen", screen.0.0))
        .await;
    moves(&his, screen, "beside the page").await;
    let both = |window: &mut Harness| window.exists("activity-page") && picture(window).is_some();
    his.draws("both of them", both).await;
    let (page, beside) = (width(&mut his, "activity-page"), picture(&mut his.window));
    assert!((page - 340.0).abs() < 1.0, "{page}");
    his.clicks(PRESS).await;
    his.reads("pressed press").await;
    assert_eq!(his.is_open().await.number, number, "it is the same page");

    // The stream came last: it is drawn where there is room for one.
    his.window.tree.resize(SMALL.0, SMALL.1);
    let no_page = |window: &mut Harness| !window.exists("activity-page");
    his.draws("the stream alone", no_page).await;
    moves(&his, screen, "without the page").await;
    his.opens().await;
    his.reads("pressed press").await;
    stands_still(&his, screen).await;
    assert_eq!(his.live.state().watching.on_canvas().count(), 1);

    his.window.tree.resize(1440, 900);
    his.draws("both of them again", both).await;
    moves(&his, screen, "beside the page again").await;
    his.clicks("activity-page-close").await;
    his.has_no_page().await;
    moves(&his, screen, "after the page").await;
    let (whole, beside) = (picture(&mut his.window), beside.expect("it was there"));
    assert!(
        whole.is_some_and(|whole| whole > beside + 300.0),
        "{whole:?}"
    );
    table.stop(his.live).await;
}

/// On the whole screen the page goes on and hears its presses, and nothing of a stream
/// under it is received. It waits there for its party.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_has_the_whole_screen_and_keeps_it_while_its_party_is_away() {
    let table = Table::start(97, &plugin("1.0.0", 0)).await;
    let (relay, jonas) = table.jonas_behind_a_relay(99).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    let number = his.is_open().await.number;
    share(&table.mila, StreamSource::Screen).await;
    let screen = (table.mila.state().me.user, StreamSource::Screen);
    his.clicks(&format!("strip-stream-{}-screen", screen.0.0))
        .await;
    moves(&his, screen, "beside the page").await;

    his.fills_the_screen().await;
    his.clicks(PRESS).await;
    his.reads("pressed press").await;
    stands_still(&his, screen).await;
    his.clicks("activity-page-screen").await;
    his.window.tree.resize(1440, 900);
    moves(&his, screen, "beside the page again").await;
    his.reads("pressed press").await;

    his.fills_the_screen().await;
    relay.set_both(CUT);
    let lost = |page: &ActivityPage| page.stands == PageStands::Lost;
    his.page("a page without its party", lost).await;
    relay.clear();
    // Also in the moment in which the party is there and has nobody in the channel yet.
    let has_left = std::cell::Cell::new(false);
    let anew = |window: &mut Harness| {
        has_left.set(has_left.get() || !is_on_screen(window));
        let texts = texts(window);
        let is_fresh = !texts.iter().any(|text| text.contains("pressed"));
        is_fresh && texts.iter().any(|text| text == "Hello Jonas")
    };
    his.draws("the page anew", anew).await;
    assert!(!has_left.get(), "it was back in the window");
    assert_eq!(his.is_open().await.number, number, "it is the same page");
    his.clicks(PRESS).await;
    his.reads("pressed press").await;
    assert!(is_on_screen(&mut his.window));
    table.stop(his.live).await;
}

const MONITOR: (u32, u32) = (2560, 1440);

impl Seat {
    /// By the button in its bar, and the window is as large as the monitor.
    async fn fills_the_screen(&mut self) {
        self.clicks("activity-page-screen").await;
        self.window.tree.resize(MONITOR.0, MONITOR.1);
        self.draws("the whole screen", is_on_screen).await;
        assert!(self.live.model.full_screen().is_some());
    }
}

fn is_on_screen(window: &mut Harness) -> bool {
    let all = (0.0, 0.0, MONITOR.0 as f32, MONITOR.1 as f32);
    window.exists("activity-page") && window.bounds("activity-page") == all
}

fn width(seat: &mut Seat, id: &str) -> f32 {
    seat.window.bounds(id).2
}

/// How wide the canvas of the pictures is.
fn picture(window: &mut Harness) -> Option<f32> {
    let canvas = "stream-canvas";
    window.exists(canvas).then(|| window.bounds(canvas).2)
}

/// The pictures of the stream go on.
async fn moves(seat: &Seat, (owner, source): StreamName, what: &str) {
    let drawn = numbers_on_show(&seat.live.model, owner, source, 4).await;
    assert_moving(&drawn, what);
}

/// The engine gives the pictures of the stream back, and the user watches it still.
async fn stands_still(seat: &Seat, (owner, source): StreamName) {
    let given_back = async {
        while !decoded(&seat.live).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    soon(given_back).await;
    let state = seat.live.state();
    assert!(state.watching.get((owner, source)).is_some());
}

/// A window that is resized tells the page so, the last size always and not each
/// one before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_hears_of_another_size_and_not_of_every_one() {
    let (table, jonas, _) = Table::with_jonas(86, &plugin("1.0.0", 0)).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;
    his.is_open().await;
    tokio::time::sleep(2 * CONTEXT_EVERY).await;
    tells(&table, &his, "heard").await;

    let began = Instant::now();
    for step in 1..=SIZES {
        his.window.tree.resize(1440 - 4 * step, 900);
        his.passes();
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let most = began.elapsed().as_millis() / CONTEXT_EVERY.as_millis() + 2;
    tokio::time::sleep(2 * CONTEXT_EVERY).await;
    tells(&table, &his, "show").await;
    his.reads("context").await;
    let texts = texts(&his.window);
    let heard = texts.iter().find(|text| text.starts_with("context"));
    let heard = heard.expect("what it heard").split(' ').count();
    assert!(
        (heard as u128) <= most,
        "{heard} of {SIZES}, and {most} at most"
    );
    assert!(most < u128::from(SIZES), "the machine is too slow to tell");
    table.stop(his.live).await;
}
