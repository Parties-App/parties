//! Answers to commands and messages in a channel
//! (docs/architecture/21-plugins.md, sections 4.3 and 9).

use std::sync::Arc;
use std::time::Instant;

use parties_plugin_host::limits::{ANSWERING, MAX_OPEN_COMMANDS};
use parties_plugin_host::world::PluginText;
use parties_plugin_host::{Busy, Deeds};
use parties_proto::v2::plugin_text::Kind;

use crate::common::outside::until;
use crate::common::{Escape, MANIFEST, command};

type Answer = (u64, Option<Result<String, String>>);

fn answers(escape: &Escape) -> Vec<Answer> {
    let answers = escape.party.answers.lock().expect("the answers");
    let text = |text: &PluginText| match text.kind.as_ref().expect("a text") {
        Kind::Plain(text) => text.clone(),
        Kind::Message(message) => message.id.clone(),
    };
    let answers = answers.iter().map(|(id, answer)| {
        let answer = answer.as_ref();
        (
            *id,
            answer.map(|answer| answer.as_ref().map(text).map_err(text)),
        )
    });
    answers.collect()
}

#[tokio::test]
async fn a_command_is_answered_once() {
    let mut escape = Escape::start().await;
    escape.run.line().command(command(1)).expect("room");
    escape.run.line().command(command(2)).expect("room");
    assert_eq!(escape.run.line().command(command(2)), Err(Busy));
    let long = "x".repeat(1001);
    escape
        .expect(&[
            ("party answer 3 hello", "false"),
            (&format!("party answer 1 {long}"), "false"),
            (&format!("party answer 1 {}", &long[1..]), "true"),
            ("party answer 1 again", "false"),
            ("party answer-error 2 no", "true"),
        ])
        .await;
    let expected = [
        (1, Some(Ok(long[1..].to_owned()))),
        (2, Some(Err("no".to_owned()))),
    ];
    assert_eq!(answers(&escape), expected);
    let line = "the answer to a command was not given: \
        a text has 1001 characters; at most 1000 are allowed";
    assert_eq!(escape.lines(), [line]);
    let heard = escape.ask("heard").await;
    assert_eq!(heard.matches("command-deal").count(), 2, "{heard}");
}

#[tokio::test]
async fn a_command_that_nobody_answers_is_told_of_after_ten_seconds() {
    let mut escape = Escape::start().await;
    let start = Instant::now();
    escape.run.line().command(command(1)).expect("room");
    while answers(&escape).is_empty() {
        assert!(start.elapsed() < ANSWERING * 2, "nobody says anything");
        tokio::time::sleep(ANSWERING / 100).await;
    }
    assert!(start.elapsed() >= ANSWERING);
    escape.expect(&[("party answer 1 late", "false")]).await;
    assert_eq!(answers(&escape), [(1, None)]);
}

#[tokio::test]
async fn whatever_ends_a_plugin_its_commands_are_told_of() {
    for how in ["trap", "stop", "drop"] {
        let mut escape = Escape::start().await;
        escape.expect(&[("say", "say")]).await;
        escape.run.line().command(command(1)).expect("room");
        let party = escape.party.clone();
        match how {
            "trap" => escape.tell(1, "trap"),
            "stop" => escape.run.stop(),
            _ => {
                drop(escape);
                let told = || party.answers.lock().expect("the answers").len() == 1;
                until("it is told", told).await;
                continue;
            }
        }
        escape.ended().await;
        assert_eq!(answers(&escape), [(1, None)], "{how}");
        assert_eq!(escape.run.line().command(command(2)), Err(Busy), "{how}");
    }
}

#[tokio::test]
async fn only_so_many_commands_wait_for_an_answer() {
    let mut escape = Escape::start().await;
    for id in 0..MAX_OPEN_COMMANDS as u64 {
        // It hears of each, and there is room for the next.
        while escape.run.line().command(command(id)).is_err() {
            tokio::task::yield_now().await;
        }
        if id % 100 == 0 {
            escape.expect(&[("say", "say")]).await;
        }
    }
    escape.expect(&[("say", "say")]).await;
    let one_more = command(MAX_OPEN_COMMANDS as u64);
    assert_eq!(escape.run.line().command(one_more), Err(Busy));
    assert_eq!(answers(&escape), []);
}

async fn with_chat() -> Escape {
    let manifest = format!("{MANIFEST}\n[capabilities]\nchat-post = true\n");
    Escape::start_with(&manifest, |_| {}).await
}

#[tokio::test]
async fn a_plugin_writes_ten_messages_in_ten_seconds() {
    let mut escape = with_chat().await;
    let long = "\u{e9}".repeat(8000);
    escape
        .expect(&[
            // What cannot be a message is none, and does not count.
            ("party post 7 ", "refused invalid"),
            (&format!("party post 7 {long}x"), "refused invalid"),
            (&format!("party post 7 {long}"), "ok 1"),
            ("party post 8 hello", "refused no-such-channel"),
            ("party delete 1", "ok"),
            ("party delete 9", "refused no-such-channel"),
        ])
        .await;
    for id in 3..=8 {
        let expected = format!("ok {id}");
        escape.expect(&[("party post 7 hello", &expected)]).await;
    }
    escape
        .expect(&[
            ("party post 7 hello", "refused too-many"),
            ("party delete 1", "refused too-many"),
        ])
        .await;
    let posts = escape.party.posts.lock().expect("the messages").len();
    assert_eq!(posts, 7 + 1);
}

/// A plugin that breaks off after every tenth message would else write as many
/// as it can be started.
#[tokio::test]
async fn a_plugin_that_is_started_again_has_no_ten_messages_more() {
    let deeds = Arc::new(Deeds::default());
    for answer in ["ok 1", "refused too-many"] {
        let manifest = format!("{MANIFEST}\n[capabilities]\nchat-post = true\n");
        let kept = Arc::clone(&deeds);
        let mut escape = Escape::start_with(&manifest, |start| start.deeds = kept).await;
        escape.expect(&[("party post 7 hello", answer)]).await;
        if answer == "ok 1" {
            for id in 2..=10 {
                let expected = format!("ok {id}");
                escape.expect(&[("party post 7 hello", &expected)]).await;
            }
        }
        escape.run.stop();
        escape.ended().await;
    }
}

#[tokio::test]
async fn who_may_not_write_does_not_ask_the_server() {
    let mut escape = Escape::start().await;
    escape
        .expect(&[
            ("party post 7 hello", "refused no-such-channel"),
            ("party delete 1", "refused no-such-channel"),
            ("party listen 1", "refused not-allowed"),
        ])
        .await;
    assert!(escape.party.posts.lock().expect("the messages").is_empty());
}
