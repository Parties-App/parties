//! Pages of plugins that misbehave (`docs/architecture/21-plugins.md` section
//! 5.6): each ends alone. The session, its chat and the other pages go on.

#[path = "support/parts_server.rs"]
mod parts_server;
#[path = "support/playing.rs"]
mod playing;
#[path = "support/running.rs"]
mod running;
mod support;

use core::time::Duration;

use parties_core::{Acted, NewMessage, PartError, PluginPageEnd, PluginPageState};
use parties_proto::v2::{self, Activity, ChannelKind, event};
use parts_server::{CARDS, Fetch, Stage, part};
use playing::MUSIC;
use running::*;
use support::{GENERAL, soon, wait_for};

/// A page is asked for what it shows no more than thirty times a second.
const BETWEEN_PAGES: Duration = Duration::from_millis(40);

/// Another channel in which the plugin is on, and an activity there: a channel
/// has one at a time.
async fn elsewhere(party: &Party, name: &str, channels: &mut Vec<u64>) -> u64 {
    let create = v2::CreateChannel {
        kind: ChannelKind::Text as i32,
        name: name.to_owned(),
        ..v2::CreateChannel::default()
    };
    let channel = soon(party.owner.request(create)).await;
    channels.push(channel.expect("a channel").expect("seen").id);
    let on = v2::SetPluginChannels {
        plugin_id: MUSIC.to_owned(),
        channel_ids: channels.clone(),
    };
    soon(party.owner.request(on)).await.expect("on there");
    let activity = playing::starts(&party.owner, *channels.last().expect("one")).await;
    let knows = |state: &parties_core::SessionState| state.plugins.activities.contains(activity);
    wait_for(&mut party.member.reader(), knows).await;
    activity
}

/// The page answers, and so does the chat.
async fn all_is_well(party: &Party, page: &mut Drawer, turn: usize) {
    let user_id = party.member.state().user_id;
    let key = format!("turn-{turn}");
    assert_eq!(page.presses(&key), Acted::Told);
    page.shows(&format!("{user_id} pressed {key}")).await;
    let sent = party
        .member
        .send_message(party.channel, NewMessage::text(&key));
    soon(sent).await.expect("sent");
    wait_for(&mut party.owner.reader(), |state| {
        let chat = state.chats.get(party.channel);
        chat.is_some_and(|chat| chat.messages.len() > turn)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_misbehaves_ends_alone() {
    let party = Party::new(163).await;
    let mut channels = vec![party.channel];
    for one in [&party.owner, &party.member] {
        soon(one.open_chat(party.channel)).await.expect("open");
    }
    let mut good = Drawer::opens(&party.member, party.activity).await;
    let ends = [
        ("x-loop", PluginPageEnd::NoAnswer),
        ("x-recurse", PluginPageEnd::BrokeOff),
        ("x-memory 200", PluginPageEnd::BrokeOff),
        ("draw twins", PluginPageEnd::WrongPages),
    ];
    for (turn, (order, end)) in ends.into_iter().enumerate() {
        let activity = elsewhere(&party, &format!("room-{turn}"), &mut channels).await;
        let mut bad = Drawer::opens(&party.member, activity).await;
        party.tells(activity, order).await;
        if end == PluginPageEnd::WrongPages {
            // One such page is left out, and what was drawn stays.
            while !matches!(bad.page.state(), PluginPageState::Over(_)) {
                // It is asked for a page after each of these.
                party.tells(activity, "answer once more").await;
                tokio::time::sleep(BETWEEN_PAGES).await;
            }
        }
        assert_eq!(bad.ends().await, end, "{order}");
        party.orders(&format!("party end {activity}")).await;
        all_is_well(&party, &mut good, turn).await;
    }
    party.server.shutdown().await;
}

/// A page that says more than anybody takes, and one on which its plugin pours,
/// hold up neither themselves nor another one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_flood_on_a_page_holds_up_nobody() {
    let party = Party::new(166).await;
    let mut channels = vec![party.channel];
    for one in [&party.owner, &party.member] {
        soon(one.open_chat(party.channel)).await.expect("open");
    }
    let mut good = Drawer::opens(&party.member, party.activity).await;
    let activity = elsewhere(&party, "flood", &mut channels).await;
    let mut floods = Drawer::opens(&party.member, activity).await;
    // As much as it likes, of which only so much is sent.
    party.tells(activity, "send 10000 16000").await;
    let pour = format!("party pour {activity} 30 16000");
    let poured = playing::obeys(&party.owner, party.channel, &pour).await;
    assert!(poured.is_ok());
    all_is_well(&party, &mut good, 0).await;
    party.tells(activity, "answer it is still there").await;
    floods.shows("it is still there").await;
    assert_eq!(floods.page.state(), PluginPageState::Open);
    // More than the page can hear at once is refused, and is not kept here.
    party.tells(activity, "x-loop").await;
    let told = (0..10_000)
        .filter(|key: &u32| floods.presses(&key.to_string()) == Acted::Told)
        .count();
    assert!(told < 10_000, "{told}");
    assert_eq!(floods.ends().await, PluginPageEnd::NoAnswer);
    all_is_well(&party, &mut good, 1).await;
    party.server.shutdown().await;
}

/// How a page ends whose server names a code by this, and gives that for it.
async fn given(seed: u8, says: &[u8], gives: &[u8]) -> PluginPageEnd {
    let stage = Stage::with_face(seed, |plugin| {
        plugin.assets = None;
        plugin.code = Some(part(says));
    });
    let mut stage = stage.await;
    let activity = Activity {
        id: 9,
        plugin_id: CARDS.to_owned(),
        channel_id: GENERAL,
        ..Activity::default()
    };
    let started = v2::ActivityStarted {
        activity: Some(activity),
        party_time_ms: 0,
    };
    stage
        .peer
        .event(event::Body::ActivityStarted(started))
        .await;
    let mut page = Drawer::new(&stage.member, 9);
    Fetch::next(&stage.peer).await.gives(gives).await;
    let end = page.ends().await;
    stage.is_well().await;
    end
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn code_that_is_not_what_it_should_be_does_not_run() {
    let wrong = given(170, b"what it names", b"what it sends").await;
    assert_eq!(wrong, PluginPageEnd::Part(PartError::Wrong));
    let unreadable = given(172, b"no code at all", b"no code at all").await;
    let is_part = matches!(unreadable, PluginPageEnd::Part(PartError::Unreadable(_)));
    assert!(is_part, "{unreadable:?}");
}
