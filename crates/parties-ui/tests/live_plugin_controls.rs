//! What a plugin that runs in the client draws, in the window: a scene with a card
//! that goes from place to place, and a switch and a field of which it never says what
//! was done to them. The page it draws for that is the one before once more, which is
//! given to nobody: so they are as it has them by the clock of the window. What
//! was entered and nobody heard stays.

#![cfg(feature = "live")]

mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use core::time::Duration;
use std::sync::{Arc, Mutex as Lock};

use common::{
    page::{Begins, PageHarness, pressed},
    page_controls::toggled,
};
use live_support::{
    plugins::{MUSIC, install, listed, owner},
    real::RealServer,
    soon,
};
use parties_core::{
    Acted, PageContext, PluginPage, RunPage, SessionHandle, plugin_page::drawing::Size,
};
use parties_plugin_api::page::Action;
use parties_proto::v2::{self, ChannelKind};
use parties_testkit::TestPlugin;
use parties_ui::fixtures::plugin_pages::Thing;
use tokio::sync::Mutex;
use wit_component::ComponentEncoder;

const SWITCH: &str = "toggle:sound";
const FIELD: &str = "field:chat";

/// The component `plugins/sketch`, which draws what it is told.
fn sketch() -> Vec<u8> {
    let module = guest::building::build("sketch", "wasm32-unknown-unknown");
    ComponentEncoder::default()
        .module(&module)
        .and_then(|encoder| encoder.validate(true).encode())
        .expect("a component")
}

fn plugin() -> TestPlugin {
    TestPlugin::new(MUSIC, "1.0.0")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings("[[command]]\nname = \"obey\"\nsummary = \"label\"\n")
        .with_server(guest::escape())
        .with_page(sketch())
}

/// Has the plugin run in this channel, and starts an activity of it there.
async fn plays(owner: &SessionHandle, channel: u64) -> u64 {
    let approve = listed(owner).await[0].approval();
    soon(owner.request(approve)).await.expect("approved");
    let plugin_id = || MUSIC.to_owned();
    let on = v2::SetPluginChannels {
        plugin_id: plugin_id(),
        channel_ids: vec![channel],
    };
    soon(owner.request(on)).await.expect("on there");
    let enable = v2::EnablePlugin {
        plugin_id: plugin_id(),
        enabled: true,
    };
    soon(owner.request(enable)).await.expect("turned on");
    let mut reader = owner.reader();
    let runs = reader.wait_for(|state| state.plugins.running.get(MUSIC).is_some());
    soon(runs).await.expect("the session lives");
    let start = v2::StartActivity {
        plugin_id: plugin_id(),
        channel_id: channel,
    };
    let activity = soon(owner.request(start)).await.expect("it starts");
    let activity = activity.activity_id;
    let knows = reader.wait_for(|state| state.plugins.activities.contains(activity));
    soon(knows).await.expect("the session lives");
    activity
}

fn wanted(activity_id: u64) -> RunPage {
    let place = Size {
        width: 800.0,
        height: 600.0,
    };
    RunPage {
        activity_id,
        context: PageContext {
            place,
            touch: false,
            dark: true,
            still: true,
            seen: true,
            language: "en".to_owned(),
        },
        all_the_same: None,
        only: None,
    }
}

/// The page with its plugin, and where somebody does something on it.
struct Shown {
    owner: SessionHandle,
    channel: u64,
    activity: u64,
    /// Nobody waits for the next page while something is done.
    page: Arc<Mutex<PluginPage>>,
    harness: PageHarness,
    /// What became of what was done last.
    became: Arc<Lock<Option<Acted>>>,
}

impl Shown {
    async fn of(owner: SessionHandle, begins: Begins) -> Self {
        let channel = owner.state().channels_of(ChannelKind::Text)[0].id;
        let activity = plays(&owner, channel).await;
        let page = owner.run_page(wanted(activity)).expect("a page");
        let page = Arc::new(Mutex::new(page));
        let became: Arc<Lock<Option<Acted>>> = Arc::default();
        let harness = PageHarness::with(Thing::row("nothing yet"), begins);
        let (hears, tells) = (Arc::clone(&page), Arc::clone(&became));
        harness.heard_by(move |action| {
            let acted = hears.try_lock().expect("nobody waits").act(action);
            let is_taken = acted != Acted::Refused;
            *tells.lock().expect("no panic") = Some(acted);
            is_taken
        });
        Self {
            owner,
            channel,
            activity,
            page,
            harness,
            became,
        }
    }

    /// Has the page do something.
    async fn tells(&self, what: &str) {
        let run = v2::RunCommand {
            plugin_id: MUSIC.to_owned(),
            channel_id: self.channel,
            name: "obey".to_owned(),
            arguments: format!("party send-all {} {what}", self.activity),
        };
        soon(self.owner.request(run)).await.expect("it answers");
    }

    /// Shows what the page gives until this stands there.
    async fn until(&mut self, text: &str) {
        while !self.harness.read().iter().any(|read| read.contains(text)) {
            let mut page = self.page.lock().await;
            let news = soon(page.next()).await.expect("it is not over");
            if news.page.is_some() {
                self.harness.show_page(Arc::clone(page.page()));
            }
        }
    }

    /// What the page heard since it was asked last, on a page that is another one
    /// for that.
    async fn heard(&mut self, what: &str) {
        self.tells("show").await;
        self.until(what).await;
    }

    async fn is_turned_off(&self) {
        let off = v2::EnablePlugin {
            plugin_id: MUSIC.to_owned(),
            enabled: false,
        };
        soon(self.owner.request(off)).await.expect("turned off");
        let mut page = self.page.lock().await;
        while soon(page.next()).await.is_some() {}
    }

    fn became(&self) -> Acted {
        let became = self.became.lock().expect("no panic").take();
        became.expect("something was done")
    }

    /// Somebody turns the switch on. What became of that?
    fn turns_it_on(&mut self) -> Acted {
        self.harness.click(SWITCH);
        self.harness.advance(4_000);
        assert!(self.harness.is_on(SWITCH));
        assert_eq!(self.harness.acted(), [toggled(SWITCH, true)]);
        self.became()
    }

    fn goes_back(&mut self) {
        self.harness.advance(1_000);
        self.harness.advance(1_000);
        assert!(!self.harness.is_on(SWITCH));
    }

    fn enters(&mut self) -> Acted {
        self.harness.key("Enter");
        self.became()
    }

    /// What is done beside the window, as often as the page takes it.
    fn overwhelms_it(&self) {
        let page = self.page.try_lock().expect("nobody waits");
        let more = || Action::Entered(FIELD.to_owned(), "more".to_owned());
        while page.act(more()) == Acted::Told {}
    }

    /// Writes and enters until the page does not take an Enter, and answers with
    /// what is written by then.
    fn writes_what_nobody_takes(&mut self) -> String {
        let mut written = String::new();
        for _ in 0..50 {
            // Whoever writes on is not done with what was entered before.
            self.harness.types("x");
            written.push('x');
            self.overwhelms_it();
            // The plugin may have taken one just now, which makes room.
            if self.enters() == Acted::Refused {
                return written;
            }
        }
        panic!("the page took every Enter");
    }

    /// Enters again until that is taken.
    async fn enters_at_last(&mut self) {
        while self.enters() == Acted::Refused {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_plugin_does_not_repeat_goes_back_and_what_nobody_heard_stays() {
    // Built before anything waits for it.
    let plugin = plugin();
    let server = RealServer::start(191);
    let (live, owner) = owner(&server, 192).await;
    install(&owner, &plugin).await;
    let mut shown = Shown::of(owner, Begins::default()).await;
    shown.until("Hello").await;
    let draws = format!("draw table {SWITCH} {FIELD}");
    shown.tells(&draws).await;
    shown.until("sound").await;

    assert_eq!(shown.turns_it_on(), Acted::Told);
    // The page is drawn once more, and is the same.
    shown.tells(&draws).await;
    let mut page = shown.page.lock().await;
    let nothing = tokio::time::timeout(Duration::from_millis(500), page.next()).await;
    assert!(nothing.is_err(), "{nothing:?}");
    drop(page);
    shown.goes_back();
    // It had heard of it, and had drawn.
    shown.heard(&format!("toggled:{SWITCH}:true")).await;
    assert!(!shown.harness.is_on(SWITCH));

    // So much waits for it that it takes no more.
    shown.tells("slow 50").await;
    shown.tells("answer slowly").await;
    shown.until("slowly").await;
    shown.harness.click(FIELD);
    let written = shown.writes_what_nobody_takes();
    shown.harness.advance(60_000);
    assert_eq!(shown.harness.written(FIELD), written);
    soon(shown.enters_at_last()).await;
    shown.harness.advance(1_000);
    assert_eq!(shown.harness.written(FIELD), "");

    // Nobody hears of what is done to a page whose plugin is gone.
    shown.harness.types("bye");
    shown.is_turned_off().await;
    assert_eq!(shown.enters(), Acted::Refused);
    shown.harness.advance(60_000);
    assert_eq!(shown.harness.written(FIELD), "bye");
    shown.harness.acted();
    assert_eq!(shown.turns_it_on(), Acted::Refused);
    shown.goes_back();
    live.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_card_of_a_plugin_is_dealt_goes_on_and_is_pressed_where_it_is() {
    const CARD: [u8; 3] = [1, 2, 3];
    let plugin = plugin();
    let server = RealServer::start(193);
    let (live, owner) = owner(&server, 194).await;
    install(&owner, &plugin).await;
    let begins = Begins {
        moving: true,
        ..Begins::default()
    };
    let mut shown = Shown::of(owner, begins).await;
    shown.until("Hello").await;

    // The scene is twice as large in the window. The card comes from above.
    shown.tells("draw card 100").await;
    shown.until("Card").await;
    shown.harness.drawn_in(CARD).is_at(400.0, 100.0);
    shown.harness.play(200);
    shown.harness.drawn_in(CARD).is_at(300.0, 200.0);
    shown.harness.play(300);
    shown.harness.drawn_in(CARD).is_at(200.0, 300.0);

    // The next page has it elsewhere.
    shown.tells("draw card 300").await;
    shown.tells("answer there").await;
    shown.until("there").await;
    shown.harness.play(200);
    shown.harness.drawn_in(CARD).is_at(400.0, 300.0);
    shown.harness.press_at((400.0, 300.0));
    assert_eq!(shown.harness.acted(), [pressed("card")]);
    assert_eq!(shown.became(), Acted::Told);
    // Its server part tells every page what was pressed, and that would take the
    // place of what the page is asked for next.
    shown.until("pressed card").await;
    shown.heard("pressed:card").await;
    live.core.stop().await;
    server.shutdown().await;
}
