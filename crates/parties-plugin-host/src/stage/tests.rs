use std::time::Duration;

use parties_proto::limits::{
    MAX_ACTIVITY_STATUS_CHARS, MAX_PAGE_PICTURE_LEN, MAX_PAGE_PICTURE_NAME, MAX_PAGE_PICTURE_SIDE,
    MAX_PLUGIN_TEXT_ARGUMENTS, MAX_PLUGIN_TEXT_KEY_CHARS,
};
use parties_proto::plugins::check_status;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{PluginArgument, PluginMessage, PluginText, PluginTimed};

use super::*;

const MIB: usize = 1024 * 1024;

fn stage(now: Instant) -> Stage {
    let mut stage = Stage::new(Arc::new(Memory::new(64 * MIB)), now);
    assert!(stage.start(1));
    stage
}

fn plain(text: &str) -> ActivityStatus {
    ActivityStatus {
        text: Some(PluginText {
            kind: Some(Kind::Plain(text.to_owned())),
        }),
        progress: None,
    }
}

/// The header of a square picture, made up to this length.
fn png(side: u32, len: usize) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0]);
    data.resize(len.max(data.len()), 0);
    data
}

#[test]
fn the_first_line_is_shown_at_once_and_the_last_a_second_later() {
    let start = Instant::now();
    let mut stage = stage(start);
    stage.set_status(1, Some(plain("one")));
    assert_eq!(stage.next_status_at(start), Some(start));
    assert_eq!(stage.due(start), [(1, Some(plain("one")))]);
    let later = start + Duration::from_millis(100);
    for text in ["two", "three", "four"] {
        stage.set_status(1, Some(plain(text)));
    }
    assert_eq!(stage.due(later), []);
    assert_eq!(stage.next_status_at(later), Some(start + STATUS_EVERY));
    let due = stage.due(start + STATUS_EVERY);
    assert_eq!(due, [(1, Some(plain("four")))]);
    assert_eq!(stage.next_status_at(later), None);
    stage.set_status(1, None);
    assert_eq!(stage.due(start + 2 * STATUS_EVERY), [(1, None)]);
}

/// The longest line there is, with this in it.
fn longest(number: usize) -> ActivityStatus {
    let argument = PluginArgument {
        name: "\u{1F0A1}".repeat(MAX_PLUGIN_TEXT_KEY_CHARS),
        value: Some(Value::Text("\u{1F0A1}".repeat(MAX_ACTIVITY_STATUS_CHARS))),
    };
    let mut arguments = vec![argument; MAX_PLUGIN_TEXT_ARGUMENTS];
    let last = arguments.last_mut().expect("some");
    let digits = format!("{number:04}");
    let rest = "\u{1F0A1}".repeat(MAX_ACTIVITY_STATUS_CHARS - digits.len());
    last.value = Some(Value::Text(digits + &rest));
    let passes = PluginTimed {
        start_ms: 1,
        end_ms: u64::MAX,
        paused_at_ms: Some(u64::MAX),
    };
    let line = ActivityStatus {
        text: Some(PluginText {
            kind: Some(Kind::Message(PluginMessage {
                id: "\u{1F0A1}".repeat(MAX_PLUGIN_TEXT_KEY_CHARS),
                arguments,
            })),
        }),
        progress: Some(passes),
    };
    assert_eq!(check_status(&line), Ok(()));
    line
}

/// What the lines a plugin shows come to, in what it is reckoned by.
fn length(lines: &[(ActivityId, Option<ActivityStatus>)]) -> usize {
    let len = |line: &Option<ActivityStatus>| line.as_ref().map_or(0, ActivityStatus::encoded_len);
    let lines = lines.iter().map(|(_, line)| len(line));
    lines.map(|len| len + STATUS_OVERHEAD as usize).sum()
}

#[test]
fn as_many_lines_are_shown_as_the_plugin_has_bytes_for() {
    let start = Instant::now();
    let mut stage = stage(start);
    assert!((2..=3).all(|id| stage.start(id)));
    for id in 1..=3 {
        stage.set_status(id, Some(longest(0)));
    }
    let shown = stage.due(start);
    assert_eq!(shown.len(), 2, "what it saved up");
    let missing = 3 * length(&shown) / 2 - STATUS_LEN_AT_ONCE as usize;
    // Exactly when there is enough for it, and not before.
    let at = stage.next_status_at(start).expect("one waits");
    let wait = Duration::from_secs_f64(missing as f64 / f64::from(STATUS_LEN_A_SECOND));
    assert!((at - start).abs_diff(wait) < Duration::from_micros(1));
    let short = Duration::from_millis(1);
    assert_eq!(stage.due(at - short), []);
    assert_eq!(stage.due(at + short), [(3, Some(longest(0)))]);
    assert_eq!(stage.next_status_at(at + short), None);
}

/// Every activity changes its line all the time, each line as long as it may
/// be.
#[test]
fn all_activities_have_their_turn_and_the_last_line_of_each_is_shown() {
    let start = Instant::now();
    let mut stage = stage(start);
    let ids = 1..=u64::from(MAX_ACTIVITIES);
    assert!(ids.clone().skip(1).all(|id| stage.start(id)));
    let mut shown = Vec::new();
    let mut now = start;
    let busy = Duration::from_secs(60);
    let mut changes = 0;
    while now - start < busy {
        changes += 1;
        for id in ids.clone() {
            stage.set_status(id, Some(longest(changes)));
        }
        shown.extend(stage.due(now));
        now += Duration::from_millis(100);
    }
    let allowed = STATUS_LEN_AT_ONCE as usize + 60 * STATUS_LEN_A_SECOND as usize;
    assert!(length(&shown) <= allowed, "{} bytes", length(&shown));
    assert!(length(&shown) > allowed * 9 / 10, "it uses what it has");
    let had_a_turn: BTreeSet<_> = shown.iter().map(|(id, _)| *id).collect();
    assert_eq!(had_a_turn.len(), ids.clone().count());

    // It falls silent: what each said last comes.
    let mut last = BTreeMap::new();
    while let Some(at) = stage.next_status_at(now) {
        now = at + Duration::from_micros(1);
        assert!(now - start < 2 * busy, "it takes less than a minute");
        let due = stage.due(now);
        assert!(!due.is_empty(), "it is woken for something");
        last.extend(due);
    }
    assert_eq!(last.len(), ids.count());
    assert!(
        last.into_values()
            .all(|line| line == Some(longest(changes)))
    );
}

/// So they can all go on with the clock of a game, say.
#[test]
fn short_lines_change_once_a_second_in_every_activity() {
    let start = Instant::now();
    let mut stage = stage(start);
    let ids = 1..=u64::from(MAX_ACTIVITIES);
    assert!(ids.clone().skip(1).all(|id| stage.start(id)));
    for second in 0..60 {
        for id in ids.clone() {
            stage.set_status(id, Some(plain(&format!("{second:060}"))));
        }
        let shown = stage.due(start + second * STATUS_EVERY);
        assert_eq!(shown.len(), ids.clone().count(), "in second {second}");
    }
}

/// A line that waits is not in the way of an activity that ended, nor the
/// other way round.
#[test]
fn what_waits_goes_with_its_activity() {
    let start = Instant::now();
    let mut stage = stage(start);
    stage.set_status(1, Some(plain("one")));
    assert!(stage.end(1).is_some());
    assert_eq!(stage.next_status_at(start), None);
    assert_eq!(stage.due(start), []);
    stage.set_status(1, Some(plain("nobody's")));
    assert_eq!(stage.next_status_at(start), None);
}

#[test]
fn an_activity_has_sixty_four_pictures_and_a_plugin_so_many_a_second() {
    let start = Instant::now();
    let mut stage = stage(start);
    let small = png(8, 100);
    for index in 0..PICTURES_AT_ONCE {
        let name = format!("cover-{index}");
        assert_eq!(stage.set_picture(1, &name, &small, start), Ok(()));
    }
    let again = |stage: &mut Stage, name: &str, now| stage.set_picture(1, name, &small, now);
    let too_many = Err(PictureRefused::TooMany);
    assert_eq!(again(&mut stage, "cover-0", start), too_many);
    let second = start + Duration::from_secs(1);
    for _ in 0..PICTURES_A_SECOND {
        assert_eq!(again(&mut stage, "cover-0", second), Ok(()));
    }
    assert_eq!(again(&mut stage, "cover-0", second), too_many);
    // The number, however long one waits.
    let hour = start + Duration::from_secs(3600);
    let has = stage.activities[&1].pictures.len();
    for index in has..MAX_PAGE_PICTURES {
        assert_eq!(again(&mut stage, &format!("cover-{index}"), hour), Ok(()));
    }
    let hour = hour + Duration::from_secs(3600);
    assert_eq!(again(&mut stage, "one-more", hour), too_many);
    assert_eq!(again(&mut stage, "cover-1", hour), Ok(()));
}

#[test]
fn a_picture_gives_its_memory_back() {
    let start = Instant::now();
    let memory = Arc::new(Memory::new(MIB));
    let mut stage = Stage::new(Arc::clone(&memory), start);
    assert!(stage.start(1) && stage.start(2));
    let half = png(8, MIB / 2);
    assert_eq!(stage.set_picture(1, "a", &half, start), Ok(()));
    assert_eq!(stage.set_picture(2, "b", &half, start), Ok(()));
    let full = Err(PictureRefused::TooMany);
    assert_eq!(stage.set_picture(2, "c", &png(8, 100), start), full);
    // In the place of another, by its removal, and by the end of an activity.
    assert_eq!(stage.set_picture(1, "a", &[], start), Ok(()));
    assert_eq!(stage.set_picture(1, "c", &half, start), Ok(()));
    assert_eq!(stage.set_picture(2, "a", &png(8, 100), start), full);
    assert!(stage.end(2).is_some());
    assert_eq!(stage.set_picture(1, "a", &half, start), Ok(()));
    assert_eq!(stage.pictures, MIB);
}

#[test]
fn what_is_no_picture_is_refused() {
    let start = Instant::now();
    let mut stage = stage(start);
    let invalid = Err(PictureRefused::Invalid);
    let refused = [
        ("a", b"GIF89a".to_vec()),
        ("a", b"\x89PNG\r\n\x1a\n".to_vec()),
        ("a", png(MAX_PAGE_PICTURE_SIDE + 1, 100)),
        ("a", png(0, 100)),
        ("a", png(8, MAX_PAGE_PICTURE_LEN + 1)),
        ("", png(8, 100)),
    ];
    for (name, data) in refused {
        assert_eq!(stage.set_picture(1, name, &data, start), invalid);
    }
    let name = "n".repeat(MAX_PAGE_PICTURE_NAME + 1);
    assert_eq!(stage.set_picture(1, &name, &png(8, 100), start), invalid);
    assert_eq!(stage.set_picture(7, "a", &png(8, 100), start), invalid);
}
