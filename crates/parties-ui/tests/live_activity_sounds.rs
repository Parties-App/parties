//! What the window gives its host to play of the page of an activity. Nothing is
//! played here: the host is this test.

#![cfg(feature = "live")]

mod activity_seat;
mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::sync::{Arc, Mutex};

use activity_seat::{Seat, plugin, tells};
use live_support::{
    Live, POLL, Setup, soon,
    table::{Table, lines},
    video::{host, join},
};
use parties_core::plugin_page::drawing::Size;
use parties_core::{PageContext, PageSound, PluginPage, RunPage};
use parties_identity::JoinLink;
use parties_proto::v2::{self, plugin_text::Kind};
use parties_ui::live::LiveOptions;

/// A file of one sample.
fn wav() -> Vec<u8> {
    let mut file = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend(48_000_u32.to_le_bytes());
    file.extend(96_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data\x02\0\0\0\0\x10");
    file
}

type Heard = Arc<Mutex<Vec<PageSound>>>;

fn count(heard: &Heard) -> usize {
    heard.lock().expect("the sounds").len()
}

/// The host is given so many, and the last of them soon.
async fn hears(heard: &Heard, sounds: usize) {
    let all = async {
        while count(heard) < sounds {
            tokio::time::sleep(POLL).await;
        }
    };
    soon(all).await;
    assert_eq!(count(heard), sounds);
}

/// The same page where its owner has it, in no window: what a page that nobody sees
/// says to the others is read here.
struct Elsewhere(PluginPage);

impl Elsewhere {
    async fn opens(table: &Table, seat: &Seat) -> Self {
        let page = table.owner.run_page(RunPage {
            activity_id: lines(&seat.live.state())[0].activity.id,
            context: PageContext {
                place: Size {
                    width: 800.0,
                    height: 600.0,
                },
                touch: false,
                dark: true,
                still: false,
                seen: true,
                language: "en".to_owned(),
            },
            all_the_same: None,
            only: None,
        });
        let mut page = Self(page.expect("a page"));
        soon(page.reads("Hello")).await;
        page
    }

    async fn reads(&mut self, text: &str) {
        let is_there = |page: &PluginPage| {
            let mut texts = page.page().nodes().iter().filter_map(|node| {
                let text = node.element.text()?.kind.as_ref()?;
                match text {
                    Kind::Plain(text) => Some(text),
                    Kind::Message(_) => None,
                }
            });
            texts.any(|one| one.contains(text))
        };
        while !is_there(&self.0) {
            self.0.next().await.expect("the page goes on");
        }
    }

    /// Waits until the page at this seat knows that nobody sees it.
    async fn hears_it_is_unseen(&mut self, table: &Table, seat: &Seat) {
        let asks = async {
            loop {
                tells(table, seat, "unseen").await;
                tokio::time::sleep(POLL).await;
            }
        };
        let says = format!("{} pressed unseen", seat.user());
        let is_said = async {
            tokio::select! {
                () = asks => {}
                () = self.reads(&says) => {}
            }
        };
        soon(is_said).await;
    }
}

/// Jonas in the voice room, at a window whose host keeps what it is to play.
async fn jonas(table: &Table, heard: &Heard) -> Seat {
    let keeps = Arc::clone(heard);
    let plays = move |sound| keeps.lock().expect("the sounds").push(sound);
    let code = soon(table.owner.request(v2::CreateJoinCode::default())).await;
    let code = JoinLink::parse_code(&code.expect("a join code").code).expect("a whole code");
    let live = Live::with(Setup {
        identity: Some(112),
        name: "Jonas",
        video: Some(host()),
        options: LiveOptions {
            page_sounds: Some(Arc::new(plays)),
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    let link = table.server.code_with(code.join_code().cloned());
    join(&live, &link).await;
    table.sits_down(&live).await;
    Seat::at(live)
}

/// The host is given each sound of a page that is open. Of a window nobody sees it
/// is one in ten seconds, and none is wanted once the page is closed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sounds_of_a_page_reach_the_host_of_its_window() {
    let plugin = plugin("1.0.0", 0).with_file("assets/deal.wav", wav());
    let table = Table::start(110, &plugin).await;
    let heard = Heard::default();
    let mut his = jonas(&table, &heard).await;
    his.starts().await;
    his.clicks("prompt-accept").await;
    his.reads("Hello Jonas").await;

    let mut hers = Elsewhere::opens(&table, &his).await;

    tells(&table, &his, "cue 2 deal.wav").await;
    hears(&heard, 2).await;
    for sound in &*heard.lock().expect("the sounds") {
        assert_eq!((&sound.name[..], sound.is_wanted()), ("deal.wav", true));
        assert_eq!(sound.sound.samples().len(), 1);
    }

    his.live.core.set_shown(false);
    hers.hears_it_is_unseen(&table, &his).await;
    tells(&table, &his, "cue 3 deal.wav").await;
    hears(&heard, 3).await;
    his.live.core.set_shown(true);
    tells(&table, &his, "show").await;
    // No more of them were taken, so no more are on their way.
    his.reads("context:unseen cued:1").await;
    let comes_back = async {
        while count(&heard) == 3 {
            tells(&table, &his, "cue 1 deal.wav").await;
            tokio::time::sleep(POLL).await;
        }
    };
    soon(comes_back).await;

    his.clicks("activity-page-close").await;
    his.has_no_page().await;
    let none = || {
        let heard = heard.lock().expect("the sounds");
        heard.iter().all(|sound| !sound.is_wanted())
    };
    let over = async {
        while !none() {
            tokio::time::sleep(POLL).await;
        }
    };
    soon(over).await;
    let before = count(&heard);
    tells(&table, &his, "cue 1 deal.wav").await;
    // Where the page is open still it has heard of all of it by then.
    tells(&table, &his, "answer that was all").await;
    soon(hers.reads("that was all")).await;
    assert_eq!(count(&heard), before);
    table.stop(his.live).await;
}
