//! Every way a page ends. The plugin hears of it once and nothing of the page
//! afterwards, and the client why.

use parties_perm::Permissions;
use parties_proto::v2::PageEndReason;

use super::activities::{
    as_fast_as_it_goes, end, hidden_channel, obeys, player, plays, started, three,
};
use super::page::Page;
use super::pages::number;
use super::runs::{enable, until};
use super::*;

/// What the plugin heard of a page until it was closed, a word for each.
/// Another page asks: what a command answers is short. Pages take turns at the
/// plugin, so what this one asks may be there before the end of the other.
pub async fn heard_of(asks: &mut Page, view: u64) -> Vec<String> {
    let begin = Instant::now();
    loop {
        let heard = asks.obeys("heard").await;
        let words = heard.split(' ');
        let of_it = words.filter(|word| word.ends_with(&format!("-{view}")));
        let of_it: Vec<String> = of_it.map(str::to_owned).collect();
        if of_it.contains(&format!("closed-{view}")) {
            return of_it;
        }
        assert!(begin.elapsed() < LONG, "it is not closed: {of_it:?}");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// It was opened, heard some messages, and was closed.
fn is_whole(view: u64, heard: &[String], messages: usize) {
    let mut expected = vec![format!("opened-{view}")];
    expected.extend(vec![format!("message-{view}"); messages]);
    expected.push(format!("closed-{view}"));
    assert_eq!(heard, expected);
}

/// What a member may no longer do in a channel, from now on.
async fn deny(server: &TestServer, channel_id: u64, member: u64, denied: Permissions) {
    let allowed = Permissions::VIEW_CHANNEL;
    let mut owner = sign_in(server, OWNER, None).await.expect("a member");
    let mut channels = owner.session.ready.channels.iter();
    let channel = channels.find(|channel| channel.id == channel_id);
    let overwrite = v2::Overwrite {
        allow: allowed.bits(),
        deny: denied.bits(),
        target: Some(v2::overwrite::Target::UserId(member)),
    };
    let set = Body::SetOverwrite(v2::SetOverwrite {
        channel_id,
        base_revision: channel.expect("the channel").revision,
        overwrite: Some(overwrite),
    });
    owner.ok(set).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_is_closed_or_whose_connection_is_gone_is_closed_for_the_plugin() {
    let dir = TempDir::new("page-closed");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    let mut asks = Page::open(&owner, id).await;

    // What it said before it closed is heard, however much waited.
    let mut page = Page::open(&bob, id).await;
    let view = number(&mut page).await;
    for index in 0..60 {
        page.tell(&format!("say {index}")).await;
    }
    page.close().await;
    is_whole(view, &heard_of(&mut asks, view).await, 61);

    let mut page = Page::open(&cleo, id).await;
    let view = number(&mut page).await;
    drop((page, cleo));
    is_whole(view, &heard_of(&mut asks, view).await, 1);
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A page that speaks while its activity ends: the plugin hears nothing of it
/// behind its end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_end_of_an_activity_ends_its_pages_after_the_last_word_of_the_plugin() {
    let dir = TempDir::new("page-over");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let another = started(&mut owner, general).await;
    let mut asks = Page::open(&owner, another).await;
    for round in 0..5 {
        let id = started(&mut owner, general).await;
        let other = started(&mut owner, general).await;
        let mut speaks = Page::open(&bob, id).await;
        let mut listens = Page::open(&cleo, id).await;
        let mut stays = Page::open(&cleo, other).await;
        let views = [number(&mut speaks).await, number(&mut listens).await];
        for index in 0..10 {
            speaks.tell(&format!("say {index}")).await;
        }
        // The plugin ends it itself in its last round.
        if round < 4 {
            let word = format!("party send-all {id} farewell");
            assert_eq!(obeys(&mut owner, general, &word).await, "ok");
            owner.ok(end(id)).await;
        } else {
            obeys(&mut owner, general, &format!("party end {id}")).await;
        }
        let (reason, heard) = listens.over().await;
        assert_eq!(reason, PageEndReason::Over);
        assert_eq!(heard, if round < 4 { &["farewell"][..] } else { &[] });
        assert_eq!(speaks.over().await.0, PageEndReason::Over);
        assert_eq!(Page::refused(&bob, id).await, PageEndReason::NotFound);
        for view in views {
            let heard = heard_of(&mut asks, view).await;
            is_whole(view, &heard, heard.len().saturating_sub(2));
        }
        assert_eq!(stays.obeys("say here").await, "say here");
        stays.close().await;
        owner.ok(end(other)).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_may_no_longer_have_a_page_loses_it_and_who_sees_no_channel_finds_none() {
    let dir = TempDir::new("page-rights");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, cleo] = three(&server).await;
    let me = bob.me();
    let hidden = hidden_channel(&mut owner, me).await;
    plays(&mut owner, &[hidden]).await;
    let id = started(&mut owner, hidden).await;
    // The same answer as for one that never was.
    assert_eq!(Page::refused(&cleo, id).await, PageEndReason::NotFound);
    assert_eq!(Page::refused(&cleo, 4242).await, PageEndReason::NotFound);

    let mut kept = Page::open(&owner, id).await;
    let mut page = Page::open(&bob, id).await;
    let view = number(&mut page).await;
    deny(&server, hidden, me, Permissions::USE_ACTIVITIES).await;
    assert_eq!(page.over().await, (PageEndReason::NotAllowed, Vec::new()));
    is_whole(view, &heard_of(&mut kept, view).await, 1);
    assert_eq!(Page::refused(&bob, id).await, PageEndReason::NotAllowed);
    assert_eq!(kept.obeys("say here").await, "say here");
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_run_that_ends_takes_its_pages_with_it_and_the_next_one_has_new_ones() {
    let dir = TempDir::new("page-restart");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, _cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;

    let mut page = Page::open(&bob, id).await;
    page.tell("trap").await;
    assert_eq!(page.over().await, (PageEndReason::Restarted, Vec::new()));
    until(&mut owner, MUSIC, PluginState::Failed).await;
    until(&mut owner, MUSIC, PluginState::Running).await;

    let mut page = Page::open(&bob, id).await;
    let view = number(&mut page).await;
    // The new run knows only what it was told itself.
    let heard = page.obeys("heard").await;
    let views = heard.split(' ').filter(|word| word.starts_with("opened-"));
    assert_eq!(views.collect::<Vec<_>>(), [format!("opened-{view}")]);
    let newer = player("1.1.0").pack();
    install(&mut owner, &newer).await.expect("updated");
    assert_eq!(page.over().await.0, PageEndReason::Restarted);
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(info.version, "1.1.0");

    let mut page = Page::open(&bob, id).await;
    owner.ok(enable(MUSIC, false)).await;
    assert_eq!(page.over().await.0, PageEndReason::Over);
    assert_eq!(Page::refused(&bob, id).await, PageEndReason::NotFound);
    soon(server.server.shutdown()).await.expect("stopped");
}
