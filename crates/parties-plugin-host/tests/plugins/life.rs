//! Runs from their first event to their last.

use std::sync::Arc;
use std::time::Duration;

use parties_plugin_host::limits::MAX_ENDS_UNHEARD;
use parties_plugin_host::world::{Activity, ChatMessage, Passage, Presence};
use parties_plugin_host::{Busy, End, Failure, PageError, Patience, StartError, folder_size};

use crate::common::{
    CHANNEL, Escape, MANIFEST, MEMBER, code, escape, host, member, new_activity, new_host,
    new_view, reason,
};

/// Waits this short, so that a test does not take half a minute.
const SHORT: Patience = Patience {
    hanging: Duration::from_millis(1500),
    stopping: Duration::from_millis(700),
};

/// What a loaded machine may add to a wait.
const SLACK: Duration = Duration::from_secs(5);

fn chat_message(id: u64) -> ChatMessage {
    ChatMessage {
        id,
        channel: CHANNEL,
        author: member(3),
        text: "hello".into(),
    }
}

/// Waits until the plugin has heard of this.
async fn until_heard(escape: &mut Escape, what: &str) {
    let start = std::time::Instant::now();
    loop {
        let heard = escape.ask("heard").await;
        if heard.contains(what) {
            return;
        }
        assert!(start.elapsed() < SLACK, "{what} never came: {heard}");
    }
}

#[tokio::test]
async fn it_hears_events_in_order() {
    let host = new_host();
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut escape = Escape::start_in(&host, code, MANIFEST, |_| {});
    let resumed = Activity {
        resumed: true,
        ..new_activity(1)
    };
    let started = escape.run.line().activity_started(resumed);
    started.expect("room");
    escape.run.line().view_opened(new_view(1, 1)).expect("room");
    let line = escape.run.line();
    let presence = Presence {
        channel: 5,
        member: member(2),
    };
    line.passed(Passage::Joined(presence.clone()));
    escape.run.line().view_opened(new_view(1, 2)).expect("room");
    line.passed(Passage::Left(presence));
    escape.run.line().view_closed(2);
    escape.run.chat_message(chat_message(9));
    until_heard(&mut escape, "chat-9").await;
    escape.run.configured();
    escape.run.chat_message(chat_message(10));
    until_heard(&mut escape, "chat-10").await;
    let heard = escape.ask("heard").await;
    let heard: Vec<_> = heard
        .split(' ')
        .filter(|event| *event != "message-1")
        .collect();
    assert_eq!(
        heard,
        [
            "configured",
            "resumed-1",
            "opened-1",
            "joined-5-2",
            "opened-2",
            "left-5-2",
            "closed-2",
            "chat-9",
            "configured",
            "chat-10",
        ]
    );
    escape.run.stop();
    assert_eq!(escape.ended().await.0, End::Finished);
}

#[tokio::test]
async fn stopping_comes_last_and_leaves_time_to_write() {
    let mut escape = Escape::start().await;
    escape.expect(&[("say hello", "say hello")]).await;
    escape.run.stop();
    assert_eq!(escape.ended().await.0, End::Finished);
    let heard = std::fs::read_to_string(escape.folder().join("stopped"));
    let heard = heard.expect("it wrote what it heard");
    assert!(heard.ends_with("message-1 stopping"), "{heard}");
}

#[tokio::test]
async fn who_ignores_stopping_is_ended() {
    let mut escape = Escape::start_with(MANIFEST, |start| start.patience = SHORT).await;
    escape.expect(&[("stubborn", "ok")]).await;
    escape.run.stop();
    let (end, took) = escape.ended().await;
    assert_eq!(end, End::CutOff);
    assert!(
        took >= SHORT.stopping - Duration::from_millis(50),
        "{took:?}"
    );
    assert!(took < SHORT.stopping + SLACK, "{took:?}");
}

#[tokio::test]
async fn a_loop_cannot_ignore_stopping_either() {
    let mut escape = Escape::start_with(MANIFEST, |start| start.patience = SHORT).await;
    escape.begin("strain loop").await;
    escape.run.stop();
    let (end, took) = escape.ended().await;
    assert_eq!(end, End::CutOff);
    assert!(took < SHORT.stopping + SLACK, "{took:?}");
}

#[tokio::test]
async fn who_takes_nothing_while_something_waits_is_hanging() {
    for how in ["strain sleep", "strain loop"] {
        let mut escape = Escape::start_with(MANIFEST, |start| start.patience = SHORT).await;
        escape.expect(&[("say hello", "say hello")]).await;
        escape.begin(how).await;
        // Nothing waits yet, and a plugin may take as long as it likes.
        tokio::time::sleep(SHORT.hanging + Duration::from_millis(500)).await;
        escape.tell(1, "say again");
        let (end, took) = escape.ended().await;
        assert_eq!(end, End::Failed(Failure::Hanging), "{how}");
        assert!(
            took >= SHORT.hanging - Duration::from_millis(50),
            "{took:?}"
        );
        assert!(took < SHORT.hanging + SLACK, "{took:?}");
        assert_eq!(escape.lines(), ["the plugin does not answer"]);
    }
}

#[tokio::test]
async fn who_fails_says_why() {
    let cases = [
        ("give-up no cards left", "the plugin gave up: no cards left"),
        (
            "exit 3",
            "the plugin gave up: it ended itself with the number",
        ),
        ("trap", "the plugin broke off: "),
    ];
    for (how, expected) in cases {
        let mut escape = Escape::start().await;
        escape.tell(1, how);
        let (end, took) = escape.ended().await;
        assert!(reason(&end).starts_with(expected), "{end:?}");
        assert!(took < SLACK, "{took:?}");
        let lines = escape.lines();
        assert_eq!(lines.last(), Some(&reason(&end)), "{lines:?}");
    }
}

#[tokio::test]
async fn nothing_is_left_of_a_plugin_that_ended() {
    for how in ["trap", "strain loop", "strain sleep"] {
        let mut escape = Escape::start_with(MANIFEST, |start| start.patience = SHORT).await;
        escape
            .expect(&[
                ("strain files 20", "20"),
                ("strain timers 100", "100"),
                ("strain tasks 100", "100"),
            ])
            .await;
        // Of the test, of the plugin, and of what it has to do with files.
        assert!(Arc::strong_count(&escape.party) > 1);
        escape.begin(how).await;
        // The plugin that stands still is to notice that it does.
        let _ = escape.run.line().activity_started(new_activity(2));
        let _ = escape.ended().await;
        drop(escape.run);
        assert_eq!(Arc::strong_count(&escape.party), 1, "{how}");
        // Windows removes no folder in which something is open.
        std::fs::remove_dir_all(escape.files.0.path()).expect("nobody has a file open");
    }
}

#[tokio::test]
async fn what_it_takes_is_told_while_it_runs() {
    let mut escape = Escape::start().await;
    let meter = escape.run.meter();
    escape.expect(&[("say hello", "say hello")]).await;
    let before = meter.read();
    assert_eq!(
        (before.memory_limit, before.disk_limit),
        (32 << 20, 1 << 20)
    );
    escape
        .expect(&[("strain memory 20", "20"), ("strain files 1", "1")])
        .await;
    escape.ask("strain run 200").await;
    let after = meter.read();
    assert!(after.memory >= before.memory + (20 << 20), "{after:?}");
    assert!(after.memory <= after.memory_limit, "{after:?}");
    let ran = after.processor - before.processor;
    assert!(ran >= Duration::from_millis(100), "{after:?}");
    assert!(after.processor <= after.running, "{after:?}");
    escape.expect(&[("file std write a 5000", "ok")]).await;
    assert_eq!(meter.read().disk, Some(5000));
    // The files stay, and so does what is known of them.
    escape.run.stop();
    let _ = escape.ended().await;
    let left = folder_size(escape.files.0.path()).expect("it can be counted");
    // It writes down that it was told to end.
    assert!(left > 5000, "{left}");
    assert_eq!(meter.read().disk, Some(left));
}

#[tokio::test]
async fn who_drops_a_run_ends_it() {
    let mut escape = Escape::start().await;
    escape.expect(&[("say hello", "say hello")]).await;
    escape.tell(1, "strain loop");
    drop(escape.run);
    tokio::time::timeout(SLACK, async {
        while Arc::strong_count(&escape.party) > 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the plugin is gone");
}

#[tokio::test]
async fn a_page_that_sends_without_end_holds_up_nobody() {
    let patience = Patience {
        hanging: Duration::from_secs(2),
        ..SHORT
    };
    let mut escape = Escape::start_with(MANIFEST, |start| start.patience = patience).await;
    escape.open_page(1, 2).await;
    escape.expect(&[("say hello", "say hello")]).await;
    escape.party.credits.lock().expect("credits").clear();
    let mut sent = 0;
    let mut refused = 0;
    let start = std::time::Instant::now();
    let mut longest = Duration::ZERO;
    let mut fewest_before = usize::MAX;
    // Longer than a plugin may hang.
    while start.elapsed() < Duration::from_secs(3) {
        for _ in 0..200 {
            match escape
                .run
                .line()
                .view_message(1, MEMBER, b"say flood"[..].into())
            {
                Ok(()) => sent += 1,
                Err(PageError::Full) => refused += 1,
                Err(other) => panic!("{other}"),
            }
        }
        let (asked, taken) = (std::time::Instant::now(), escape.credits());
        escape.tell(2, "say calm");
        assert_eq!(escape.answer(2).await, "say calm");
        longest = longest.max(asked.elapsed());
        fewest_before = fewest_before.min(escape.credits() - taken);
    }
    assert!(refused > 0, "the queue of the page never was full");
    assert!(longest < Duration::from_secs(1), "{longest:?}");
    // Sixty-four of the other page waited, and it was not behind all of them.
    assert!(fewest_before < 16, "{fewest_before}");
    // What was taken is given back, and nothing else.
    let credits = escape.party.credits.lock().expect("credits").clone();
    let taken = credits.iter().filter(|credit| credit.view == 1);
    assert!(taken.clone().all(|credit| credit.bytes == 9));
    let taken = taken.count();
    assert!(taken <= sent && sent - taken <= 64, "{taken} of {sent}");
}

#[tokio::test]
async fn a_message_is_paid_back_when_it_is_taken() {
    let mut escape = Escape::start().await;
    escape.expect(&[("say hello", "say hello")]).await;
    escape.begin("strain sleep").await;
    let before = escape.credits();
    for _ in 0..64 {
        escape.tell(1, "say more");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    // One reads and never takes the next.
    assert_eq!(escape.credits(), before);
    let more = escape
        .run
        .line()
        .view_message(1, MEMBER, b"say too much"[..].into());
    assert_eq!(more, Err(PageError::Full));
    // Nobody else is refused for it.
    escape.run.line().view_opened(new_view(1, 2)).expect("room");
    escape.tell(2, "say something");
}

#[tokio::test]
async fn a_plugin_that_does_not_fit_is_not_started() {
    let code = code().await;
    let options = parties_plugin_host::HostOptions {
        memory_mb: 50,
        ..Default::default()
    };
    let small = parties_plugin_host::PluginHost::new(&options).expect("the engine starts");
    let compiled = small.compile(escape().to_vec()).await.expect("it compiles");
    let mut first = Escape::start_in(&small, compiled.clone(), MANIFEST, |_| {});
    let other = first.folder().with_file_name("other");
    let start = |code| {
        let manifest = parties_plugin_api::Manifest::parse(MANIFEST).expect("a manifest");
        let (party, _) = crate::common::Party::new();
        parties_plugin_host::Start::new(code, manifest, other.clone(), party)
    };
    let refused = small.start(start(compiled.clone())).err().expect("no room");
    assert!(
        matches!(
            refused,
            StartError::Memory {
                needed: 32,
                free: 18
            }
        ),
        "{refused}"
    );
    // Another host has room of its own.
    drop(host().start(start(code)).expect("room"));
    first.run.stop();
    assert_eq!(first.run.ended().await, End::Finished);
    drop(small.start(start(compiled)).expect("room again"));
}

#[tokio::test]
async fn there_are_sixty_four_activities_at_a_time() {
    let escape = Escape::start().await;
    for id in 2..=64 {
        escape
            .run
            .line()
            .activity_started(new_activity(id))
            .expect("room");
    }
    let more = escape.run.line().activity_started(new_activity(65));
    assert_eq!(more, Err(Busy));
    escape.run.line().activity_ended(3);
    escape
        .run
        .line()
        .activity_started(new_activity(65))
        .expect("room");
}

/// Somebody who starts and ends activities without a pause holds up nobody
/// but themselves.
#[tokio::test]
async fn none_begins_while_the_ends_of_too_many_wait() {
    let escape = Escape::start().await;
    escape.begin("strain sleep").await;
    let line = escape.run.line();
    for id in 1000..1000 + MAX_ENDS_UNHEARD as u64 {
        line.activity_started(new_activity(id)).expect("room");
        line.activity_ended(id);
    }
    for _ in 0..100 {
        assert_eq!(line.activity_started(new_activity(2)), Err(Busy));
    }
}

#[tokio::test]
async fn how_it_ended_is_told_as_often_as_it_is_asked() {
    let mut escape = Escape::start().await;
    escape.tell(1, "give-up no more");
    let end = End::Failed(Failure::Error("no more".into()));
    for _ in 0..3 {
        assert_eq!(escape.ended().await.0, end);
    }
}

#[tokio::test]
async fn a_plugin_is_given_nothing_but_its_folder() {
    let mut escape = Escape::start().await;
    let nothing = "variables 0 arguments 0 place  input 0";
    escape
        .expect(&[("given 2", nothing), ("given 3", nothing)])
        .await;
}
