//! What the window gives its host to play of the page of an activity. Nothing is
//! played here: the host is this test.

#![cfg(feature = "live")]

mod activity_seat;
mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use activity_seat::{Seat, plugin, tells};
use live_support::{
    Live, POLL, Setup, soon,
    table::Table,
    video::{host, join},
};
use parties_core::PageSound;
use parties_identity::JoinLink;
use parties_proto::v2;
use parties_ui::live::LiveOptions;

/// What was said of the window is with the page long before that, and so is a sound
/// that was asked for.
const SETTLES: Duration = Duration::from_millis(400);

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

async fn hears(heard: &Heard, sounds: usize) {
    let all = async {
        while count(heard) < sounds {
            tokio::time::sleep(POLL).await;
        }
    };
    soon(all).await;
    tokio::time::sleep(SETTLES).await;
    assert_eq!(count(heard), sounds);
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

    tells(&table, &his, "cue 2 deal.wav").await;
    hears(&heard, 2).await;
    for sound in &*heard.lock().expect("the sounds") {
        assert_eq!((&sound.name[..], sound.is_wanted()), ("deal.wav", true));
        assert_eq!(sound.sound.samples().len(), 1);
    }

    his.live.core.set_shown(false);
    tokio::time::sleep(SETTLES).await;
    tells(&table, &his, "cue 3 deal.wav").await;
    hears(&heard, 3).await;
    his.live.core.set_shown(true);
    tokio::time::sleep(SETTLES).await;
    tells(&table, &his, "show").await;
    his.reads("context:unseen").await;
    tells(&table, &his, "cue 1 deal.wav").await;
    hears(&heard, 4).await;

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
    tells(&table, &his, "cue 1 deal.wav").await;
    tokio::time::sleep(SETTLES).await;
    assert_eq!(count(&heard), 4);
    table.stop(his.live).await;
}
