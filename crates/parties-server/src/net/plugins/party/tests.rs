//! How fast a plugin may ask, with a clock of the test.

use super::*;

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
    let party = Party::new(plugin, RunId(1), world, PartyClock::start());
    let ask = async |times: u32| {
        let begin = Instant::now();
        for _ in 0..times {
            party.channels().await;
        }
        begin.elapsed()
    };
    let saved = 100;
    assert_eq!(
        ask(1000).await,
        999 * BETWEEN_QUESTIONS,
        "one after the other"
    );
    tokio::time::sleep(Duration::from_secs(3600)).await;
    assert_eq!(QUESTIONS_SAVED, saved * BETWEEN_QUESTIONS);
    assert_eq!(ask(saved).await, Duration::ZERO, "it had a pause");
    assert_eq!(ask(1000).await, 999 * BETWEEN_QUESTIONS, "it is used up");

    // Members are asked for in parts, each of them a question.
    tokio::time::sleep(Duration::from_secs(3600)).await;
    party.members(vec![1; 3 * MAX_MEMBERS_ASKED]).await;
    drop(party);
    assert_eq!(world_task.await.expect("it ends"), 1000 + 100 + 1000 + 3);
}
