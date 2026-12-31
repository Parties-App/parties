//! How fast a plugin may ask, with a clock of the test.

use tokio::time::Instant;

use super::*;
use crate::net::wall_clock;

/// A question takes this long.
const BETWEEN: Duration = Duration::from_millis(1);

fn book() -> Arc<Book> {
    Arc::new(Book::new())
}

/// The world has more to do than to answer one plugin that asks as fast as it
/// can.
#[tokio::test(start_paused = true)]
async fn a_plugin_that_asks_without_end_waits_for_its_turn() {
    let (world, mut asked) = mpsc::channel(1);
    // An answer that does not come is one of a world that wants the plugin no
    // more, and as good as any here.
    let world_task = tokio::spawn(async move {
        let mut questions = 0;
        while asked.recv().await.is_some() {
            questions += 1;
        }
        questions
    });
    let plugin = PluginId::parse("org.example.music").expect("an id");
    let (_asks, may_ask) = watch::channel(true);
    let clock = PartyClock::start(wall_clock());
    let party = Party::new(plugin, RunId(1), world, clock, may_ask, book());
    let ask = async |times: u32| {
        let begin = Instant::now();
        for _ in 0..times {
            party.channels().await;
        }
        begin.elapsed()
    };
    let saved = 100;
    assert_eq!(ask(1000).await, 999 * BETWEEN, "one after the other");
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert_eq!(QUESTIONS_SAVED, saved * BETWEEN);
    assert_eq!(ask(saved).await, Duration::ZERO, "it had a pause");
    assert_eq!(ask(1000).await, 999 * BETWEEN, "it is used up");

    // Members are asked for in parts, each of them a question.
    tokio::time::sleep(Duration::from_secs(3600)).await;
    party.members(vec![1; 3 * MAX_MEMBERS_ASKED]).await;
    drop(party);
    assert_eq!(world_task.await.expect("it ends"), 1000 + 100 + 1000 + 3);
}

/// It would never hear of whoever comes between the answer and the moment the
/// world knows of it.
#[tokio::test(start_paused = true)]
async fn a_plugin_the_world_does_not_know_of_waits_with_its_questions() {
    let plugin = PluginId::parse("org.example.music").expect("an id");
    let (world, mut asked) = mpsc::channel(8);
    let (asks, may_ask) = watch::channel(false);
    let start = |may_ask| {
        let (plugin, world) = (plugin.clone(), world.clone());
        let clock = PartyClock::start(wall_clock());
        let party = Party::new(plugin, RunId(1), world, clock, may_ask, book());
        tokio::spawn(async move { party.in_voice(1).await })
    };
    let first = start(may_ask);
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(asked.try_recv().is_err(), "nothing is asked yet");
    asks.send_replace(true);
    drop(asked.recv().await.expect("now it is"));
    assert!(first.await.expect("it ends").is_empty());

    // A run that ended before that does not wait for ever.
    let (asks, may_ask) = watch::channel(false);
    let second = start(may_ask);
    drop(asks);
    drop(asked.recv().await.expect("it is asked"));
    second.await.expect("it ends");
}
