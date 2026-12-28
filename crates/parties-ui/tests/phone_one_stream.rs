//! A phone watches one stream at a time: whatever is pressed on its pages,
//! and wherever its "back" leads, no second one is behind the one it shows.

mod common;

use std::collections::BTreeSet;

use common::{
    looks::safe_area,
    phone::{Phone, SIZE},
    room::{IVAN, SARA, room, shared, watched},
};
use parties_ui::{
    Command,
    model::{CenterView, RoomStream, ShellState, StreamName, StreamSource},
};

const WIDE: (u32, u32) = (844, 390);

/// What of the phone changes the stream, fills it, or leads to another page.
const PRESSED: [&str; 14] = [
    "phone-stage-press",
    "phone-still-3-screen",
    "phone-still-4-screen",
    "phone-tile-2",
    "phone-tile-3",
    "phone-tile-4",
    "phone-stream-close",
    "phone-stream-fill",
    "phone-stream-shrink",
    "phone-tab-parties",
    "phone-tab-chat",
    "phone-tab-room",
    "phone-open-members",
    "phone-back",
];

/// Both screens have a camera beside them too.
fn many() -> ShellState {
    let mut state = shared();
    let streams = &mut room(&mut state).streams;
    let camera = streams[2].clone();
    streams.extend([IVAN, SARA].map(|owner| RoomStream {
        owner,
        ..camera.clone()
    }));
    state
}

/// The one stream that is watched, or none.
fn only(phone: &Phone, after: &str) -> Option<StreamName> {
    let state = phone.window.model.snapshot();
    let streams: Vec<StreamName> = state.watching.streams.iter().map(|it| it.name()).collect();
    assert!(streams.len() <= 1, "{after}: {streams:?}");
    assert_eq!(state.watching.apart().count(), 0, "{after}");
    let shown = phone.window.model.stream_of_phone().map(|it| it.name());
    assert_eq!(shown, streams.first().copied(), "{after}");
    shown
}

/// Presses, goes back and turns without a plan, the same way every time.
#[test]
fn nothing_a_finger_does_leaves_a_second_stream_behind_the_one_on_show() {
    let mut number: u32 = 20_261_226;
    let mut next = |below: usize| {
        number ^= number << 13;
        number ^= number >> 17;
        number ^= number << 5;
        number as usize % below
    };
    let mut phone = Phone::sized(many(), SIZE, safe_area(SIZE));
    phone.press("phone-tab-room");
    let mut size = SIZE;
    let (mut seen, mut replaced) = (BTreeSet::new(), 0);
    let mut before = only(&phone, "the start");
    for step in 0..400 {
        let there: Vec<&str> = PRESSED.into_iter().filter(|id| phone.exists(id)).collect();
        let choice = next(there.len() + 2);
        let what = match there.get(choice) {
            Some(id) => {
                phone.press(id);
                *id
            }
            None if choice == there.len() => {
                phone.back();
                "back"
            }
            None => {
                size = if size == SIZE { WIDE } else { SIZE };
                phone.window.tree.resize(size.0, size.1);
                phone.safe_area(safe_area(size));
                "a turn"
            }
        };
        let after = format!("{step}: {what}");
        let shown = only(&phone, &after);
        seen.extend(shown.map(|(owner, source)| (owner.0, source == StreamSource::Camera)));
        replaced += usize::from(before.is_some() && shown.is_some() && shown != before);
        before = shown;
        for command in phone.sent() {
            let of_the_canvas = matches!(
                command,
                Command::AddStream(_)
                    | Command::PopOutStream(_)
                    | Command::GoBack
                    | Command::GoForward
            );
            assert!(!of_the_canvas, "{after}: {command:?}");
        }
        // Its pictures come while the room is in view, which it is for the
        // core only with the page that shows them, or the list over it.
        let has_page = ["phone-stage", "phone-stream-ground", "phone-members"]
            .into_iter()
            .any(|id| phone.exists(id));
        let is_in_view = phone.window.model.snapshot().center == CenterView::Room;
        assert!(shown.is_none() || is_in_view == has_page, "{after}");
    }
    assert!(seen.len() >= 4, "too few of them were watched: {seen:?}");
    assert!(
        replaced >= 5,
        "one took the place of another {replaced} times"
    );
}

#[test]
fn another_stream_takes_the_place_of_the_one_on_the_stage() {
    let mut phone = Phone::new(watched());
    phone.press("phone-tab-room");
    let screen = only(&phone, "at first");
    phone.press("phone-still-3-screen");
    let other = only(&phone, "after the still");
    assert!(other.is_some() && other != screen);
    // Its way back leads out of the stream, not to the one before it.
    assert!(phone.back());
    assert_eq!(only(&phone, "back"), None);
    assert!(phone.exists("phone-stage-press"));
}

/// The guard of the desktop, which takes a press in the same place within half
/// a second for the second half of the one before, is not on the phone. The
/// still that was tapped is gone by then: it hears nothing while it fades.
#[test]
fn a_finger_that_taps_twice_watches_twice() {
    let mut phone = Phone::new(shared());
    phone.press("phone-tab-room");
    phone.sent();
    let (x, y, width, height) = phone.bounds("phone-still-3-screen");
    let at = (x + width / 2.0, y + height / 2.0);
    phone.touch(at);
    phone.advance(150);
    phone.advance(150);
    phone.touch(at);
    phone.settle();
    let watch = |owner| Command::WatchStream(owner, StreamSource::Screen);
    assert_eq!(phone.sent(), [watch(SARA), watch(IVAN)]);
}
