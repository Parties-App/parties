//! The page of an activity in the windows of two members, run by the engine of
//! each, against `plugins/escape` and `plugins/sketch` on the real server: what
//! opens it, what somebody does on it, and everything that can become of it.

#![cfg(feature = "live")]

mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::{
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

use common::{Harness, audit::nodes};
use live_support::{
    Live, POLL, STEP, config,
    plugins::install,
    real::TempDir,
    soon,
    table::{CUT, POKER, Table, goes_into, has_right, lines},
};
use parties_core::EngineConfig;
use parties_perm::Permissions;
use parties_plugin_api::page::Action;
use parties_proto::v2;
use parties_testkit::{LinkImpairment, TestPlugin};
use parties_ui::{
    Command,
    commands::ActivityCommand,
    model::{ActivityPage, PageOffer, PageStands, ShellState},
};
use wit_component::ComponentEncoder;

const PRESS: &str = "page:press";
/// A page hears of another size so often at most.
const CONTEXT_EVERY: Duration = Duration::from_millis(100);
/// How many sizes a window has one after the other.
const SIZES: u32 = 60;
const FIELD: &str = "in page:field:chat-field";

/// The component `plugins/sketch`, and with another edition the same by another
/// hash.
fn sketch(edition: u8) -> Vec<u8> {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    let built = BUILT.get_or_init(|| {
        let module = guest::building::build("sketch", "wasm32-unknown-unknown");
        ComponentEncoder::default()
            .module(&module)
            .and_then(|encoder| encoder.validate(true).encode())
            .expect("a component")
    });
    // A section for whoever wants one: its kind, its length, a name of a letter.
    [&built[..], &[0, 2, 1, b'a' + edition]].concat()
}

fn plugin(version: &str, edition: u8) -> TestPlugin {
    TestPlugin::new(POKER, version)
        .made_by("Example Games")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(concat!(
            "[activity]\nchannels = [\"voice\"]\nopens = \"page\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n"
        ))
        .with_texts("name = Poker\nsummary = Cards.\nlabel = Obey\n")
        .with_server(guest::escape())
        .with_file("client.wasm", sketch(edition))
}

/// Somebody at their window.
struct Seat {
    live: Live,
    window: Harness,
}

impl Seat {
    fn at(live: Live) -> Self {
        let window = Harness::on_model_in(live.model.clone(), false, (1440, 900));
        Self { live, window }
    }

    /// Draws the window, and lets the turns of the page in it come.
    fn passes(&mut self) {
        self.window.pass();
        self.window.tree.tick_timers_at(Instant::now());
    }

    /// Draws the window until it is so.
    async fn draws(&mut self, what: &str, is_so: impl Fn(&mut Harness) -> bool) {
        let deadline = tokio::time::Instant::now() + STEP;
        loop {
            self.passes();
            if is_so(&mut self.window) {
                return;
            }
            if tokio::time::Instant::now() >= deadline {
                let page = self.live.state().activities.page;
                let reads: Vec<_> = texts(&self.window);
                panic!("never drawn: {what}; the page is {page:?} and it reads {reads:?}");
            }
            tokio::time::sleep(POLL).await;
        }
    }

    async fn reads(&mut self, text: &str) {
        let has = |window: &mut Harness| texts(window).iter().any(|one| one.contains(text));
        self.draws(text, has).await;
    }

    async fn has(&mut self, id: &str) {
        self.draws(id, |window| window.exists(id)).await;
    }

    async fn clicks(&mut self, id: &str) {
        self.has(id).await;
        self.window.click(id);
        self.passes();
    }

    /// Starts the activity by the mouse.
    async fn starts(&mut self) {
        self.clicks("room-activities").await;
        self.clicks("activity-row-org.example.poker-start").await;
    }

    /// Presses the line of what runs.
    async fn opens(&mut self) {
        let runs = |state: &ShellState| lines(state).iter().any(|line| line.can_open);
        let state = self.live.until("a line that opens", runs).await;
        let id = lines(&state)[0].activity.id;
        self.clicks(&format!("activity-{id}")).await;
    }

    /// The same where the user said nothing of the plugin yet.
    async fn opens_first(&mut self) {
        self.opens().await;
        self.clicks("prompt-accept").await;
        self.reads("Hello").await;
    }

    async fn page(&self, what: &str, is_so: impl Fn(&ActivityPage) -> bool) -> ActivityPage {
        let has = |state: &ShellState| state.activities.page.as_ref().is_some_and(&is_so);
        let state = self.live.until(what, has).await;
        state.activities.page.expect("it was there")
    }

    async fn is_open(&self) -> ActivityPage {
        let is = |page: &ActivityPage| page.stands == PageStands::Open;
        self.page("an open page", is).await
    }

    /// It is over, with this title, and the frame says it.
    async fn is_over(&mut self, title: &str) -> PageOffer {
        let is = |page: &ActivityPage| match &page.stands {
            PageStands::Over(notice) => notice.title == title,
            _ => false,
        };
        let page = self.page(title, is).await;
        self.reads(title).await;
        assert!(!self.window.exists(PRESS), "nothing of the plugin is left");
        match page.stands {
            PageStands::Over(notice) => notice.offers,
            _ => unreachable!("it was over"),
        }
    }

    async fn has_no_page(&mut self) {
        let none = |state: &ShellState| state.activities.page.is_none();
        self.live.until("no page", none).await;
        self.draws("no frame", |window| !window.exists("activity-page"))
            .await;
    }

    fn user(&self) -> u64 {
        self.live.state().me.user.0
    }
}

fn texts(window: &Harness) -> Vec<String> {
    let nodes = nodes(&window.tree).into_iter();
    nodes.filter_map(|node| node.text).collect()
}

/// Has every page of what runs do something.
async fn tells(table: &Table, seat: &Seat, what: &str) {
    let id = lines(&seat.live.state())[0].activity.id;
    table.obeys(&format!("party send-all {id} {what}")).await;
}

fn with_notes(folder: &Path) -> EngineConfig {
    EngineConfig {
        page_notes: Some(folder.to_owned()),
        ..config()
    }
}

/// Nothing of a page is left: the code of each that runs or is made ready has a
/// note, which goes with the last of them.
async fn is_all_given_back(notes: &Path) {
    let left = || {
        let entries = std::fs::read_dir(notes).into_iter().flatten().flatten();
        let notes = entries.filter(|it| it.path().extension() == Some("note".as_ref()));
        notes.count()
    };
    let gone = async {
        while left() > 0 {
            tokio::time::sleep(POLL).await;
        }
    };
    soon(gone).await;
}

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
    assert_eq!(his.is_over("Poker was updated").await, PageOffer::OpenIt);
    is_all_given_back(notes.path()).await;
    his.clicks("activity-page-again").await;
    his.reads("Hello Jonas").await;
    his.clicks(PRESS).await;
    his.reads(&format!("{} pressed press", his.user())).await;

    let role = table.owner.state().everyone_role_id;
    let right = Permissions::USE_ACTIVITIES;
    has_right(&table, role, table.room.0, right, false).await;
    let offer = his.is_over("You cannot open this here any more").await;
    assert_eq!(offer, PageOffer::Close);
    is_all_given_back(notes.path()).await;
    has_right(&table, role, table.room.0, right, true).await;
    his.opens().await;
    his.reads("Hello Jonas").await;

    let off = v2::EnablePlugin {
        plugin_id: POKER.to_owned(),
        enabled: false,
    };
    soon(table.owner.request(off)).await.expect("turned off");
    assert_eq!(his.is_over("Poker is over").await, PageOffer::Close);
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
        assert_eq!(his.is_over(says).await, PageOffer::OpenAgain);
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

/// The party has the plugin and sends nothing of it: that ends, and can be tried
/// again. Whoever leaves while it is made ready has nothing of it any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_does_not_come_is_given_up_and_goes_with_its_room() {
    let table = Table::start(76, &plugin("1.0.0", 0)).await;
    let notes = TempDir::new("window-slow");
    let config = EngineConfig {
        part_timeout: Duration::from_secs(3),
        ..with_notes(notes.path())
    };
    let (relay, jonas) = table.behind_a_relay(78, config).await;
    let mut his = Seat::at(jonas);
    his.starts().await;
    his.has("prompt-accept").await;
    // So slow that the connection lives and the page does not come.
    relay.set_downlink(LinkImpairment::impair(0.0, 0, 0, 60_000.0));
    his.clicks("prompt-accept").await;
    his.reads("Getting Poker ready").await;
    his.has("activity-page-progress").await;
    let offer = his.is_over("Poker could not be opened").await;
    assert_eq!(offer, PageOffer::TryAgain);

    // The engine asks for nothing again right after it failed.
    let gets_ready = |page: &ActivityPage| matches!(page.stands, PageStands::GettingReady { .. });
    while !his
        .live
        .state()
        .activities
        .page
        .is_some_and(|page| gets_ready(&page))
    {
        if matches!(
            his.page("a page", |_| true).await.stands,
            PageStands::Over(_)
        ) {
            his.clicks("activity-page-again").await;
        }
        tokio::time::sleep(POLL).await;
    }
    his.reads("Getting Poker ready").await;
    his.live.dispatch(Command::LeaveRoom);
    his.has_no_page().await;
    is_all_given_back(notes.path()).await;
    relay.clear();
    goes_into(&his.live, table.room).await;
    his.live.settled().await;
    assert!(his.live.state().activities.page.is_none(), "not by itself");
    his.opens().await;
    his.reads("Hello Jonas").await;
    let page = his.is_open().await.number;
    let close = Command::Activities(ActivityCommand::Close(page));
    his.live.dispatch(close);
    his.has_no_page().await;
    is_all_given_back(notes.path()).await;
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
