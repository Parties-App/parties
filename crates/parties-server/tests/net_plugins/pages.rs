//! Pages of activities, from the client over the server to the plugin and back.

use parties_proto::limits::PAGE_PICTURE_WINDOW;
use parties_proto::v2::PageEndReason;
use parties_proto::v2::page_client_frame::Kind as ToServer;
use parties_testkit::{ImpairedRelay, LinkImpairment};

use super::activities::{as_fast_as_it_goes, end, obeys, plays, started, three};
use super::page::{Heard, Page, in_time};
use super::*;

/// The number of a page, as its plugin has it.
pub async fn number(page: &mut Page) -> u64 {
    let whose = page.obeys("whose").await;
    let number = whose.split(' ').nth(1).expect("a number");
    number.parse().expect("a number")
}

/// A member behind a network that loses packets and brings them out of order.
async fn far_away(server: &TestServer, seed: u8) -> (Raw, ImpairedRelay) {
    let relay = ImpairedRelay::start(server.address, seed.into()).expect("a relay on loopback");
    let member = wire::sign_in_at(server, relay.front_addr(), seed).await;
    relay.set_both(LinkImpairment::impair(0.05, 10, 5, 0.0));
    (member, relay)
}

/// Says this many things to the plugin, which says each of them back.
async fn talk(page: &mut Page, name: &str, count: usize) {
    let mut said = Vec::new();
    for index in 0..count {
        said.extend(page.tell(&format!("say {name} {index}")).await);
    }
    while said.len() < count {
        said.push(page.text().await);
    }
    let expected = (0..count).map(|index| format!("say {name} {index}"));
    assert!(said.iter().cloned().eq(expected), "{said:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn messages_go_both_ways_in_order_and_none_is_lost_on_a_bad_line() {
    let dir = TempDir::new("page-messages");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    drop((bob, cleo));
    let (bob, near) = far_away(&server, 2).await;
    let (cleo, far) = far_away(&server, 3).await;
    let mut of_bob = Page::open(&bob, id).await;
    let mut of_cleo = Page::open(&cleo, id).await;

    // More than may wait at once, so that both sides wait for each other.
    let (one, other) = (
        talk(&mut of_bob, "bob", 150),
        talk(&mut of_cleo, "cleo", 150),
    );
    tokio::join!(one, other);
    let dropped = near.uplink_stats().dropped() + far.downlink_stats().dropped();
    assert!(dropped > 0, "nothing was lost on the way");

    // Large ones too, in both directions at once.
    let large = format!("say {}", "x".repeat(16_000));
    for page in [&mut of_bob, &mut of_cleo] {
        assert_eq!(page.obeys(&large).await, large);
    }
    let poured = tokio::spawn(async move {
        obeys(&mut owner, general, &format!("party pour {id} 20 60000")).await
    });
    for page in [&mut of_bob, &mut of_cleo] {
        for index in 0..20 {
            let text = page.text().await;
            assert_eq!(text.len(), 60_000);
            assert_eq!(text.trim_end(), index.to_string());
        }
    }
    assert_eq!(poured.await.expect("poured"), "poured");

    // Who said it is what the server knows, whatever the message says.
    let whose = of_bob.obeys("whose").await;
    assert!(
        whose.ends_with(&format!(" of {id} by {}", bob.me())),
        "{whose}"
    );
    let other = of_cleo.obeys("whose").await;
    assert!(
        other.ends_with(&format!(" of {id} by {}", cleo.me())),
        "{other}"
    );
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Two devices of a member are two pages, each with a number of its own, and
/// so are two pages of one device.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_of_a_connection_and_hears_what_is_for_it() {
    let dir = TempDir::new("page-numbers");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, _cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let (id, other) = (
        started(&mut owner, general).await,
        started(&mut owner, general).await,
    );
    let phone = sign_in(&server, 2, None).await.expect("a member");
    let mut pages = [
        Page::open(&bob, id).await,
        Page::open(&bob, id).await,
        Page::open(&phone, id).await,
        Page::open(&bob, other).await,
    ];
    let mut numbers = Vec::new();
    for page in &mut pages {
        numbers.push(number(page).await);
    }
    let mut each = numbers.clone();
    each.sort_unstable();
    each.dedup();
    assert_eq!(each.len(), 4, "{numbers:?}");

    // One of them, those of an activity, and only then all.
    let one = format!("party send {} 3", numbers[2]);
    assert_eq!(obeys(&mut owner, general, &one).await, "ok");
    for (activity, text) in [(id, "here"), (other, "there")] {
        let all = format!("party send-all {activity} {text}");
        assert_eq!(obeys(&mut owner, general, &all).await, "ok");
    }
    assert_eq!(pages[2].text().await, "mmm");
    for page in &mut pages[..3] {
        assert_eq!(page.text().await, "here");
    }
    assert_eq!(pages[3].text().await, "there");
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_time_of_the_party_is_the_first_a_page_hears() {
    let dir = TempDir::new("page-time");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, _cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    let now = async |by: &mut Raw| -> u64 {
        let now = obeys(by, general, "party now").await;
        now.parse().expect("a time")
    };
    let before = now(&mut owner).await;
    let mut page = Page::ask(&bob, id).await;
    let Heard::Time(time) = page.next().await else {
        panic!("the time first");
    };
    assert!(before <= time && time <= now(&mut owner).await);
    page.close().await;

    // Also where the plugin has something to say as soon as there is a page.
    assert_eq!(obeys(&mut owner, general, "greet").await, "ok");
    for _ in 0..20 {
        let mut page = Page::open(&bob, id).await;
        assert_eq!(page.text().await, "hello");
        page.close().await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

fn file(picture: &parties_proto::plugins::page::ArrivedPicture) -> (&str, usize) {
    let file = picture.file.as_ref();
    if let Some(file) = file {
        assert!(file.starts_with(b"\x89PNG"), "it is what the plugin gave");
    }
    (&picture.name, file.map_or(0, Bytes::len))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_comes_in_parts_with_messages_between_and_goes_with_its_activity() {
    let dir = TempDir::new("page-pictures");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, bob, _cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    let mut page = Page::open(&bob, id).await;
    let wants = |name: &str| ToServer::Picture(name.to_owned());

    // One that is not there yet is told of when it is.
    page.write(wants("cover")).await.expect("written");
    assert_eq!(file(&page.picture().await), ("cover", 0));
    let set = format!("party picture {id} cover 64 300000");
    assert_eq!(obeys(&mut owner, general, &set).await, "ok");
    assert_eq!(file(&page.picture().await), ("cover", 300_000));

    // A page that takes nothing more for a while gets a few parts, and then a
    // message all the same.
    page.says_taken = false;
    let set = format!("party picture {id} cover 64 500000");
    assert_eq!(obeys(&mut owner, general, &set).await, "ok");
    in_time(async { while page.next().await != Heard::Part {} }).await;
    page.tell("say hello").await;
    let mut parts = 1;
    let text = async {
        loop {
            match page.next().await {
                Heard::Text(text) => break text,
                Heard::Part => parts += 1,
                other => assert!(matches!(other, Heard::Taken | Heard::Time(_)), "{other:?}"),
            }
        }
    };
    assert_eq!(in_time(text).await, "say hello");
    assert!(parts * 16 * 1024 <= PAGE_PICTURE_WINDOW, "{parts}");
    page.close().await;

    let mut page = Page::open(&bob, id).await;
    page.write(wants("cover")).await.expect("written");
    assert_eq!(file(&page.picture().await), ("cover", 500_000));
    let gone = format!("party no-picture {id} cover");
    assert_eq!(obeys(&mut owner, general, &gone).await, "ok");
    assert_eq!(file(&page.picture().await), ("cover", 0));

    // The next activity has none of them.
    assert_eq!(obeys(&mut owner, general, &set).await, "ok");
    assert_eq!(file(&page.picture().await), ("cover", 500_000));
    owner.ok(end(id)).await;
    assert_eq!(page.over().await.0, PageEndReason::Over);
    let next = started(&mut owner, general).await;
    let mut page = Page::open(&bob, next).await;
    page.write(wants("cover")).await.expect("written");
    assert_eq!(file(&page.picture().await), ("cover", 0));
    soon(server.server.shutdown()).await.expect("stopped");
}
