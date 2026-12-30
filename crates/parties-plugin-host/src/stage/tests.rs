use std::time::Duration;

use super::*;
use crate::world::{Argument, Message};

const MIB: usize = 1024 * 1024;

fn stage(now: Instant) -> Stage {
    let mut stage = Stage::new(Arc::new(Memory::new(64 * MIB)), now);
    assert!(stage.start(1));
    stage
}

fn plain(text: &str) -> Status {
    Status {
        text: Text::Plain(text.to_owned()),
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

#[test]
fn the_parts_of_a_line_have_a_length() {
    let message = |arguments| Status {
        text: Text::Message(Message {
            id: "playing".into(),
            arguments,
        }),
        progress: None,
    };
    let argument = |len| Argument {
        name: "track".into(),
        value: ArgumentValue::Text("\u{e4}".repeat(len)),
    };
    let most = MAX_STATUS_CHARS;
    assert_eq!(status_fault(&plain(&"\u{e4}".repeat(most))), None);
    assert!(status_fault(&plain(&"a".repeat(most + 1))).is_some());
    let most_arguments = vec![argument(most); MAX_STATUS_ARGUMENTS];
    assert_eq!(status_fault(&message(most_arguments)), None);
    let more = vec![argument(1); MAX_STATUS_ARGUMENTS + 1];
    assert!(status_fault(&message(more)).is_some());
    assert!(status_fault(&message(vec![argument(most + 1)])).is_some());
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
    for index in has..MAX_PICTURES {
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
        ("a", png(MAX_PICTURE_SIDE + 1, 100)),
        ("a", png(0, 100)),
        ("a", png(8, MAX_PICTURE_LEN + 1)),
        ("", png(8, 100)),
    ];
    for (name, data) in refused {
        assert_eq!(stage.set_picture(1, name, &data, start), invalid);
    }
    let name = "n".repeat(MAX_PICTURE_NAME + 1);
    assert_eq!(stage.set_picture(1, &name, &png(8, 100), start), invalid);
    assert_eq!(stage.set_picture(7, "a", &png(8, 100), start), invalid);
}
