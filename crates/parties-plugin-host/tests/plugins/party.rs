//! Our interfaces, but for sound, commands and chat.

use std::sync::Arc;
use std::time::Instant;

use parties_plugin_host::Deeds;
use parties_plugin_host::limits::MAX_STARTS;
use parties_plugin_host::world::{ActivityStatus, PluginText};
use parties_proto::v2::plugin_text::Kind;

use crate::common::{Done, Escape, MANIFEST};

const SETTINGS: &str = r#"
[[setting]]
key = "given"
kind = "text"
label = "given"
default = "not this"

[[setting]]
key = "greeting"
kind = "text"
label = "greeting"
default = "hello"

[[setting]]
key = "blind"
kind = "number"
label = "blind"
least = 1
most = 100
default = 5

[[setting]]
key = "open"
kind = "toggle"
label = "open"
default = true

[[setting]]
key = "nothing"
kind = "text"
label = "nothing"

[[setting]]
key = "dealers"
kind = "roles"
label = "dealers"
"#;

async fn with_settings() -> Escape {
    Escape::start_with(&format!("{MANIFEST}{SETTINGS}"), |_| {}).await
}

#[tokio::test]
async fn it_asks_about_the_party() {
    let mut escape = with_settings().await;
    escape
        .expect(&[
            ("party members 3 9 1 3 3", "member-3,member-1"),
            ("party channels", "table"),
            ("party in-voice 7", "member-2,member-3"),
            ("party in-voice 8", ""),
            ("party allowed 1 7", "true"),
            ("party allowed 2 7", "false"),
            ("party now", "1000"),
        ])
        .await;
    *escape.party.now.lock().expect("the clock") = 2500;
    escape.expect(&[("party now", "2500")]).await;
}

#[tokio::test]
async fn a_setting_has_the_value_of_the_owner_or_of_the_manifest() {
    let mut escape = with_settings().await;
    escape
        .expect(&[
            ("party setting given", "text by the owner"),
            ("party setting greeting", "text hello"),
            ("party setting blind", "number 5"),
            ("party setting open", "toggle true"),
            ("party setting nothing", "none"),
            ("party setting dealers", "none"),
            ("party setting unknown", "none"),
            ("party has-role-of 1 dealers", "RoleAnswer::Yes"),
            ("party has-role-of 2 dealers", "RoleAnswer::No"),
            ("party has-role-of 1 greeting", "RoleAnswer::NotSet"),
            ("party has-role-of 1 unknown", "RoleAnswer::NotSet"),
        ])
        .await;
}

#[tokio::test]
async fn it_starts_and_ends_only_what_is_its_own() {
    let mut escape = Escape::start().await;
    escape
        .expect(&[
            ("party start 7 2", "ok 40"),
            ("party start 8 2", "refused no-such-channel"),
        ])
        .await;
    escape.tell(1, "party end 99");
    escape.tell(1, "party end 1");
    let mut ended = Vec::new();
    while ended.is_empty() {
        if let Done::Ended(activity) = escape.next().await {
            ended.push(activity);
        }
    }
    assert_eq!(ended, [1]);
}

/// What the server refuses counts as well, and a plugin that is started again
/// has no ten more. What runs it may end whenever it likes.
#[tokio::test]
async fn it_starts_ten_activities_in_ten_seconds() {
    let deeds = Arc::new(Deeds::default());
    for is_first in [true, false] {
        let kept = Arc::clone(&deeds);
        let mut escape = Escape::start_with(MANIFEST, |start| start.deeds = kept).await;
        if is_first {
            let refused = ("party start 8 2", "refused no-such-channel");
            escape.expect(&[refused]).await;
            for _ in 1..MAX_STARTS {
                escape.expect(&[("party start 7 2", "ok 40")]).await;
            }
        }
        let one_more = ("party start 7 2", "refused too-many");
        escape.expect(&[one_more]).await;
        escape.tell(1, "party end 1");
        while escape.next().await != Done::Ended(1) {}
        escape.run.stop();
        escape.ended().await;
    }
}

#[tokio::test]
async fn it_sends_only_to_open_pages_and_no_more_than_fits() {
    let mut escape = Escape::start().await;
    escape.open_page(1, 2).await;
    escape.open_page(5, 3).await;
    escape.expect(&[("party send-all 5 to-five", "ok")]).await;
    assert_eq!(escape.answer(3).await, "to-five");
    escape
        .expect(&[
            ("party send 2 65536", "ok"),
            ("party send 2 65537", "refused too-long"),
            ("party send 9 1", "refused closed"),
            ("party send-all 9 text", "refused closed"),
        ])
        .await;
    escape.run.line().view_closed(2);
    escape.expect(&[("party send 2 1", "refused closed")]).await;
    escape.run.line().activity_ended(5);
    escape
        .expect(&[
            ("party send 3 1", "refused closed"),
            ("party send-all 5 text", "refused closed"),
        ])
        .await;
    assert_eq!(escape.answer(2).await.len(), 65536);
}

#[tokio::test]
async fn a_status_line_changes_once_a_second_and_the_last_one_counts() {
    let mut escape = Escape::start().await;
    let start = Instant::now();
    escape.expect(&[("party status 1 line-0", "ok")]).await;
    // The others are given when that one is seen, however fast they come.
    while escape.statuses.is_empty() {
        if let Done::Status(activity, status) = escape.next().await {
            escape.statuses.push((activity, status));
        }
    }
    for index in 1..50 {
        let line = format!("party status 1 line-{index}");
        escape.expect(&[(&line, "ok")]).await;
    }
    let plain = |text: &str| ActivityStatus {
        text: Some(PluginText {
            kind: Some(Kind::Plain(text.to_owned())),
        }),
        progress: None,
    };
    let mut shown = escape.statuses.clone();
    while shown.last() != Some(&(1, Some(plain("line-49")))) {
        if let Done::Status(activity, status) = escape.next().await {
            shown.push((activity, status));
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    assert!(shown.len() >= 2, "{shown:?}");
    assert!(
        (shown.len() as f64) <= seconds + 2.0,
        "{shown:?} in {seconds}"
    );
}

#[tokio::test]
async fn a_status_line_that_breaks_a_rule_is_not_shown() {
    let mut escape = Escape::start().await;
    let long = "x".repeat(129);
    escape
        .expect(&[
            (&format!("party status 1 {long}"), "ok"),
            ("party status-message 1 me 9", "ok"),
            (&format!("party status-message 1 {long} 1"), "ok"),
            // It ends before it starts; it stands still after its end.
            ("party status-timed 1 10 9 none", "ok"),
            ("party status-timed 1 10 20 21", "ok"),
            ("party status-message 1 me 8", "ok"),
        ])
        .await;
    let backwards = "what passes ends before it begins, or stands still outside of that";
    let faults = [
        "a text has 129 characters; at most 128 are allowed",
        "9 arguments; at most 8 are allowed",
        "an argument has 129 characters; at most 128 are allowed",
        backwards,
        backwards,
    ];
    let lines = faults.map(|fault| format!("a status line was not shown: {fault}"));
    assert_eq!(escape.lines(), lines);
    while escape.statuses.is_empty() {
        let done = escape.next().await;
        if let Done::Status(activity, status) = done {
            escape.statuses.push((activity, status));
        }
    }
    let (_, status) = &escape.statuses[0];
    let text = status.as_ref().and_then(|status| status.text.as_ref());
    let kind = text.and_then(|text| text.kind.as_ref());
    assert!(matches!(kind, Some(Kind::Message(message)) if message.arguments.len() == 8));
}

#[tokio::test]
async fn a_picture_is_checked_before_anybody_sees_it() {
    let mut escape = Escape::start().await;
    escape
        .expect(&[
            ("party picture 1 cover 1024 1000", "ok"),
            ("party picture 1 cover 1025 1000", "refused invalid"),
            ("party picture 1 cover 0 1000", "refused invalid"),
            ("party picture 1 cover 64 524288", "ok"),
            ("party picture 1 cover 64 524289", "refused invalid"),
            ("party picture 9 cover 64 1000", "refused invalid"),
            ("party no-picture 1 cover", "ok"),
        ])
        .await;
}

#[tokio::test]
async fn pictures_count_to_the_memory_of_a_plugin() {
    let mut escape = Escape::start().await;
    let mut given = 0;
    let refused = loop {
        let answer = escape
            .ask(&format!("party picture 1 cover-{given} 64 524288"))
            .await;
        if answer != "ok" {
            break answer;
        }
        given += 1;
    };
    assert_eq!(refused, "refused too-many");
    // 32 MiB in all, of which its own code takes some.
    assert!((32..64).contains(&given), "{given}");
}
