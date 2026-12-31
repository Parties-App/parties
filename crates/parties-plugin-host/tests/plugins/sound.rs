//! What a plugin plays (docs/architecture/21-plugins.md, section 6.4). The
//! pace of the frames is tested with a clock of the test in `src/sounds.rs`;
//! here it is only seen that the real one is asked.

use std::time::Instant;

use parties_plugin_host::End;
use parties_plugin_host::world::{EndReason, Layout, NewSound, SoundEnd};

use crate::common::outside::until;
use crate::common::{Escape, MANIFEST, Sound, new_activity};

/// Two seconds of one channel.
const AHEAD: usize = 192_000;

async fn start() -> Escape {
    let manifest = format!("{MANIFEST}\n[capabilities]\nvoice-play = true\n");
    Escape::start_with(&manifest, |_| {}).await
}

/// The frames of a sound so far.
fn frames(escape: &Escape, id: u64) -> usize {
    let sounds = escape.party.sounds.lock().expect("the sounds");
    let is_frame = |sound: &&Sound| matches!(sound, Sound::Frame { sound, .. } if *sound == id);
    sounds.iter().filter(is_frame).count()
}

fn end_of(escape: &Escape, id: u64) -> Option<EndReason> {
    let sounds = escape.party.sounds.lock().expect("the sounds");
    let ends = sounds.iter().filter_map(|sound| match sound {
        Sound::Ended(end) if end.sound == id => Some(end.reason),
        _ => None,
    });
    let ends: Vec<_> = ends.collect();
    assert!(ends.len() <= 1, "{ends:?}");
    ends.first().copied()
}

#[tokio::test]
async fn a_sound_is_taken_two_seconds_ahead_and_sent_as_it_is_heard() {
    let mut escape = start().await;
    let begun = Instant::now();
    escape.expect(&[("sound play 1 mono", "ok 1")]).await;
    let taken = escape.ask("sound write 9600000 500").await;
    let taken: usize = taken.parse().expect("a number");
    let passed = begun.elapsed().as_millis() as usize;
    // What was sent made room for as much again.
    let most = AHEAD + (passed / 20 + 1) * 1920;
    assert!((AHEAD..=most).contains(&taken), "{taken} in {passed} ms");
    let sent = frames(&escape, 1);
    let passed = begun.elapsed().as_millis() as usize;
    assert!(
        (1..=passed / 20 + 1).contains(&sent),
        "{sent} in {passed} ms"
    );
    let position: usize = escape
        .ask("sound position")
        .await
        .parse()
        .expect("a number");
    assert!(
        position >= sent * 20 && position.is_multiple_of(20),
        "{position}"
    );

    escape.expect(&[("sound pause", "ok")]).await;
    let paused = frames(&escape, 1);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(frames(&escape, 1), paused);
    let position = escape.ask("sound position").await;
    assert_eq!(position, (paused * 20).to_string());
    escape.expect(&[("sound resume", "ok")]).await;
    until("it goes on", || frames(&escape, 1) > paused).await;

    escape.expect(&[("sound drop", "ok")]).await;
    assert_eq!(end_of(&escape, 1), Some(EndReason::Stopped));
    let heard = escape.ask("heard").await;
    assert!(heard.contains("EndReason::Stopped-1"), "{heard}");
    let sounds = escape.party.sounds.lock().expect("the sounds");
    let first = NewSound {
        activity: 1,
        id: 1,
        layout: Layout::Mono,
    };
    assert_eq!(sounds[0], Sound::Started(first));
    let frame = Sound::Frame {
        activity: 1,
        sound: 1,
        samples: vec![0x0101; 960],
    };
    assert_eq!(sounds[1], frame);
    assert!(matches!(sounds.last(), Some(Sound::Ended(_))));
}

#[tokio::test]
async fn a_sound_ends_when_all_of_it_was_sent() {
    let mut escape = start().await;
    escape
        .expect(&[
            ("sound play 1 stereo", "ok 1"),
            // Five frames and a piece.
            ("sound write 20000 5000", "20000"),
            ("sound play 1 mono", "refused busy"),
        ])
        .await;
    assert_eq!(end_of(&escape, 1), None);
    escape.expect(&[("sound close", "ok")]).await;
    until("it ends", || end_of(&escape, 1).is_some()).await;
    assert_eq!(end_of(&escape, 1), Some(EndReason::Finished));
    assert_eq!(frames(&escape, 1), 6);
    let heard = escape.ask("heard").await;
    assert!(heard.contains("EndReason::Finished-1"), "{heard}");
    // The plugin still holds it, and another may begin.
    escape
        .expect(&[("sound position", "104"), ("sound play 1 mono", "ok 2")])
        .await;
}

#[tokio::test]
async fn a_sound_ends_with_its_activity() {
    let mut escape = start().await;
    let started = escape.run.line().activity_started(new_activity(2));
    started.expect("room");
    escape
        .expect(&[
            ("sound play 2 mono", "ok 1"),
            ("sound write 192000 5000", "192000"),
        ])
        .await;
    // It waits for room, and hears that none will come.
    escape.tell(1, "sound write 9600000 5000");
    escape.run.line().activity_ended(2);
    let written = escape.answer(1).await;
    assert!(written.ends_with(" then dropped"), "{written}");
    until("it ends", || end_of(&escape, 1).is_some()).await;
    assert_eq!(end_of(&escape, 1), Some(EndReason::CutOff));
    let heard = loop {
        let heard = escape.ask("heard").await;
        if heard.contains("ended-2") {
            break heard.replace("message-1 ", "");
        }
    };
    assert!(heard.contains("EndReason::CutOff-1 ended-2"), "{heard}");
    escape
        .expect(&[("sound play 2 mono", "refused no-such-activity")])
        .await;
}

#[tokio::test]
async fn whatever_ends_a_plugin_ends_its_sounds() {
    for how in ["trap", "stop", "drop"] {
        let mut escape = start().await;
        escape
            .expect(&[
                ("sound play 1 mono", "ok 1"),
                ("sound write 192000 5000", "192000"),
            ])
            .await;
        let party = escape.party.clone();
        match how {
            "trap" => escape.tell(1, "trap"),
            "stop" => escape.run.stop(),
            _ => drop(escape),
        }
        // One that comes to its end by itself lets go of it before.
        let reason = if how == "stop" {
            EndReason::Stopped
        } else {
            EndReason::CutOff
        };
        let end = Sound::Ended(SoundEnd {
            activity: 1,
            sound: 1,
            reason,
        });
        let is_over = || party.sounds.lock().expect("the sounds").last() == Some(&end);
        until(how, is_over).await;
    }
}

#[tokio::test]
async fn who_may_not_play_is_told_why() {
    let mut escape = start().await;
    escape
        .expect(&[("sound play 9 mono", "refused no-such-activity")])
        .await;
    *escape.party.is_voice.lock().expect("a flag") = false;
    escape
        .expect(&[("sound play 1 mono", "refused not-voice")])
        .await;
    *escape.party.is_voice.lock().expect("a flag") = true;
    escape.expect(&[("sound play 1 mono", "ok 2")]).await;
    // Without the capability nobody asks the server.
    let mut escape = Escape::start().await;
    escape
        .expect(&[("sound play 1 mono", "refused no-such-activity")])
        .await;
    assert!(escape.party.sounds.lock().expect("the sounds").is_empty());
}

#[tokio::test]
async fn who_hears_of_no_end_plays_no_more() {
    let mut escape = start().await;
    // It reads no events meanwhile.
    escape
        .expect(&[("sound play-many 1 1000", "128 then busy")])
        .await;
    // It hears of one behind every message.
    for _ in 0..100 {
        escape.expect(&[("say", "say")]).await;
    }
    escape.expect(&[("sound play-many 1 50", "50")]).await;
    escape.run.stop();
    assert_eq!(escape.ended().await.0, End::Finished);
}

#[tokio::test]
async fn sounds_count_to_what_is_held_for_a_plugin() {
    let mut escape = start().await;
    // 384,000 bytes of each, of 16 MiB. The plugin keeps the last alone, so
    // the others are of a page each.
    let mut played = 0;
    for activity in 2..60 {
        let started = escape.run.line().activity_started(new_activity(activity));
        started.expect("room");
        let answer = escape.ask(&format!("sound keep {activity} stereo")).await;
        if answer == "refused busy" {
            break;
        }
        played += 1;
    }
    assert_eq!(played, 16 * 1024 * 1024 / 384_000);
    escape.expect(&[("sound let-go", "ok")]).await;
    escape.expect(&[("sound keep 2 stereo", "ok")]).await;
}
