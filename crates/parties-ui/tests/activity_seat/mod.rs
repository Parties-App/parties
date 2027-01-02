//! Somebody at a window with the page of an activity in it, and the plugin it is
//! of: `plugins/escape` on the server and `plugins/sketch` in the window.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use std::{path::Path, sync::OnceLock, time::Instant};

use parties_core::EngineConfig;
use parties_testkit::TestPlugin;
use parties_ui::model::{ActivityPage, PageOffer, PageStands, ShellState};
use wit_component::ComponentEncoder;

use crate::common::{Harness, audit::nodes};
use crate::guest;
use crate::live_support::{
    Live, POLL, STEP, config, soon,
    table::{POKER, Table, lines},
};

/// What the page of `plugins/sketch` has to press.
pub const PRESS: &str = "page:press";

/// The component `plugins/sketch`, and with another edition the same by another
/// hash.
pub fn sketch(edition: u8) -> Vec<u8> {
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

pub fn plugin(version: &str, edition: u8) -> TestPlugin {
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
pub struct Seat {
    pub live: Live,
    pub window: Harness,
}

impl Seat {
    pub fn at(live: Live) -> Self {
        let window = Harness::on_model_in(live.model.clone(), false, (1440, 900));
        Self { live, window }
    }

    /// Draws the window, and lets the turns of the page in it come.
    pub fn passes(&mut self) {
        self.window.pass();
        self.window.tree.tick_timers_at(Instant::now());
    }

    /// Draws the window until it is so.
    pub async fn draws(&mut self, what: &str, is_so: impl Fn(&mut Harness) -> bool) {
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

    pub async fn reads(&mut self, text: &str) {
        let has = |window: &mut Harness| texts(window).iter().any(|one| one.contains(text));
        self.draws(text, has).await;
    }

    pub async fn has(&mut self, id: &str) {
        self.draws(id, |window| window.exists(id)).await;
    }

    pub async fn clicks(&mut self, id: &str) {
        self.has(id).await;
        self.window.click(id);
        self.passes();
    }

    /// Starts the activity by the mouse.
    pub async fn starts(&mut self) {
        self.starts_one(POKER).await;
    }

    /// The same of another plugin than the one of these tests.
    pub async fn starts_one(&mut self, plugin: &str) {
        self.clicks("room-activities").await;
        self.clicks(&format!("activity-row-{plugin}-start")).await;
    }

    /// Presses the line of what runs.
    pub async fn opens(&mut self) {
        let runs = |state: &ShellState| lines(state).iter().any(|line| line.can_open);
        let state = self.live.until("a line that opens", runs).await;
        let id = lines(&state)[0].activity.id;
        self.clicks(&format!("activity-{id}")).await;
    }

    /// The same where the user said nothing of the plugin yet.
    pub async fn opens_first(&mut self) {
        self.opens().await;
        self.clicks("prompt-accept").await;
        self.reads("Hello").await;
    }

    pub async fn page(&self, what: &str, is_so: impl Fn(&ActivityPage) -> bool) -> ActivityPage {
        let has = |state: &ShellState| state.activities.page.as_ref().is_some_and(&is_so);
        let state = self.live.until(what, has).await;
        state.activities.page.expect("it was there")
    }

    pub async fn is_open(&self) -> ActivityPage {
        let is = |page: &ActivityPage| page.stands == PageStands::Open;
        self.page("an open page", is).await
    }

    /// It is over, with this title, and the frame says it.
    pub async fn is_over(&mut self, title: &str) {
        self.ends(title, None).await;
    }

    /// The same, and it offers this. What can be opened now is known a moment after
    /// the page is over, when the party has said more: the two are waited for
    /// together.
    pub async fn is_over_and_offers(&mut self, title: &str, offer: PageOffer) {
        self.ends(title, Some(offer)).await;
    }

    async fn ends(&mut self, title: &str, offer: Option<PageOffer>) {
        let is = |page: &ActivityPage| match &page.stands {
            PageStands::Over(notice) => {
                notice.title == title && offer.is_none_or(|offer| notice.offers == offer)
            }
            _ => false,
        };
        self.page(&format!("{title}, {offer:?}"), is).await;
        self.reads(title).await;
        assert!(!self.window.exists(PRESS), "nothing of the plugin is left");
    }

    pub async fn has_no_page(&mut self) {
        let none = |state: &ShellState| state.activities.page.is_none();
        self.live.until("no page", none).await;
        self.draws("no frame", |window| !window.exists("activity-page"))
            .await;
    }

    pub fn user(&self) -> u64 {
        self.live.state().me.user.0
    }
}

pub fn texts(window: &Harness) -> Vec<String> {
    let nodes = nodes(&window.tree).into_iter();
    nodes.filter_map(|node| node.text).collect()
}

/// Has every page of what runs do something.
pub async fn tells(table: &Table, seat: &Seat, what: &str) {
    let id = lines(&seat.live.state())[0].activity.id;
    table.obeys(&format!("party send-all {id} {what}")).await;
}

pub fn with_notes(folder: &Path) -> EngineConfig {
    EngineConfig {
        page_notes: Some(folder.to_owned()),
        ..config()
    }
}

/// Nothing of a page is left: the code of each that runs or is made ready has a
/// note, which goes with the last of them.
pub async fn is_all_given_back(notes: &Path) {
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
