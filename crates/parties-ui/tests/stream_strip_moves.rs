//! Headless tests of what moves in the strip under a stream that is
//! watched: the keyboard, the scrolling, and the tiles that come and go.

mod common;

use common::{
    Harness, close,
    presses::{key_down, key_up},
    strip::*,
};
use lurq::app::events::{MouseButton, ScrollPhase};
use parties_ui::{
    Command,
    model::{RoomActivity, ShellState, StreamSource, UserId},
    theme::{LightId, Tokens},
};

// --- The keyboard ---

/// The button of the tile `id` that watches, leaves or brings back.
fn button(id: &str) -> String {
    format!("{id}-button")
}

fn add(id: &str) -> String {
    format!("{id}-add")
}

fn names(shell: &Harness) -> Vec<u64> {
    let canvas = shell.model.canvas();
    canvas.iter().map(|(owner, _)| owner.0).collect()
}

/// The controls of the strip that Tab stops at, from the bar of the stream
/// that is alone on the canvas.
fn stops_after_the_bar(shell: &mut Harness) -> Vec<String> {
    shell.over_stream();
    focus(shell, "stream-back");
    let mut stops = Vec::new();
    for _ in 0..12 {
        shell.key("Tab");
        let on = shell.focused().unwrap_or_default();
        if on.starts_with("strip-") {
            stops.push(on);
        }
    }
    stops
}

#[test]
fn the_strip_is_one_stop_whose_buttons_the_arrows_go_through() {
    let mut shell = Harness::with(strip(3, 2));
    shell
        .model
        .dispatch(Command::WatchStream(UserId(4), StreamSource::Screen));
    shell.pass();
    // Tab enters at the first that is watched, after the controls of the
    // stream.
    let stops = stops_after_the_bar(&mut shell);
    assert_eq!(stops, [button(SECOND)], "one stop, and no person");

    focus(&mut shell, &button(SECOND));
    for (key, on) in [
        ("ArrowRight", button(CAMERA)),
        ("ArrowRight", add(CAMERA)),
        ("ArrowRight", add(CAMERA)),
        ("ArrowLeft", button(CAMERA)),
        ("ArrowLeft", button(SECOND)),
        ("ArrowLeft", add(FIRST)),
        ("ArrowLeft", button(FIRST)),
        ("ArrowLeft", button(FIRST)),
        ("End", add(CAMERA)),
        ("Home", button(FIRST)),
    ] {
        shell.key(key);
        assert_eq!(shell.focused(), Some(on), "{key}");
    }
    // The menu key opens the card of who shares.
    shell.keys("F10", true);
    let card = shell.model.snapshot().profile_card.map(|card| card.user);
    assert_eq!(card, Some(UserId(2)));
    assert_eq!(names(&shell), [4]);
}

#[test]
fn with_two_on_the_canvas_the_keyboard_enters_at_the_first_of_them_in_the_strip() {
    let mut shell = Harness::with(strip(3, 2));
    for command in [
        Command::WatchStream(UserId(3), StreamSource::Camera),
        Command::AddStream((UserId(4), StreamSource::Screen)),
    ] {
        shell.model.dispatch(command);
        shell.pass();
    }
    focus(&mut shell, "strip-stream-2-screen-button");
    shell.key("Tab");
    shell.key("Shift");
    shell.keys("Tab", true);
    assert_eq!(shell.focused(), Some(button(SECOND)));
}

/// Where the keyboard is after each of the buttons.
#[test]
fn the_keyboard_stays_on_the_tile_whose_button_it_pressed() {
    let mut shell = Harness::with(strip(3, 1));
    focus(&mut shell, &button(SECOND));
    shell.key("ArrowRight");
    assert_eq!(shell.focused(), Some(add(SECOND)));
    // "Add" goes: "Stop watching" on the same tile.
    shell.key("Enter");
    shell.pass();
    assert_eq!(names(&shell), [2, 4]);
    assert!(!shell.exists(&add(SECOND)));
    assert_eq!(shell.focused(), Some(button(SECOND)));
    assert!(shell.ringed());
    later(&mut shell);
    // "Stop watching": "Watch" on the same tile.
    shell.key(" ");
    shell.pass();
    assert_eq!(names(&shell), [2]);
    assert_eq!(shell.focused(), Some(button(SECOND)));
    later(&mut shell);
    // "Watch": "Stop watching" there. A key that is held is one press.
    for _ in 0..5 {
        key_down(&mut shell, "Enter");
        assert_eq!(names(&shell), [4]);
        assert_eq!(shell.focused(), Some(button(SECOND)));
        later(&mut shell);
    }
    key_up(&mut shell, "Enter");
    // The last one: its tile in the room.
    shell.key("Enter");
    shell.pass();
    assert_eq!(names(&shell), [0; 0]);
    assert!(!shell.exists("stream-strip"));
    assert_eq!(shell.focused().as_deref(), Some("stage-stream-4"));
    assert!(shell.ringed());
}

/// The user's own tile in the room is only shown: what can be pressed on it
/// is the way to its diagnostics.
#[test]
fn after_ones_own_stream_the_keyboard_is_still_on_its_tile() {
    let mut state = strip(2, 2);
    let mut own = state.voice_rooms[0].streams[0].clone();
    own.owner = UserId(1);
    state.voice_rooms[0].streams.push(own);
    state.watching.streams[0].owner = UserId(1);
    let mut shell = Harness::with(state);
    focus(&mut shell, &button("strip-stream-1-screen"));
    shell.key("Enter");
    shell.pass();
    assert!(shell.exists("streams-grid"));
    let on = shell.focused().unwrap_or_default();
    assert!(on.starts_with("stage-stream-1"), "{on}");
}

/// It does not stay in wait for a later time either.
#[test]
fn the_mouse_takes_the_keyboard_nowhere() {
    let mut shell = Harness::with(strip(3, 1));
    // Left by a key, with another that stays.
    press(&mut shell, SECOND, "add");
    later(&mut shell);
    focus(&mut shell, &button(SECOND));
    shell.key("Enter");
    shell.pass();
    assert_eq!(shell.focused(), Some(button(SECOND)));
    press(&mut shell, FIRST, "button");
    assert!(shell.exists("streams-grid"));
    assert_eq!(shell.focused(), None);

    let mut shell = Harness::with(strip(3, 1));
    press(&mut shell, SECOND, "add");
    assert_eq!(shell.focused(), None);
}

/// The picture reaches the edge of the tile, and the ring is on the button.
#[test]
fn the_ring_of_the_keyboard_is_on_the_button() {
    let mut shell = Harness::moving(strip(3, 1));
    focus(&mut shell, &button(FIRST));
    shell.key("ArrowRight");
    shell.settle();
    // It looks as under the pointer.
    assert_eq!(words(&mut shell, SECOND), ["Watch", "Add"]);
    let tokens = Tokens::for_light(LightId::Night);
    assert!(ringed_in(&mut shell, &button(SECOND), tokens.on_accent));
    shell.key("ArrowRight");
    shell.settle();
    assert!(ringed_in(&mut shell, &add(SECOND), tokens.focus_ring));
    assert!(!ringed_in(&mut shell, &button(SECOND), tokens.on_accent));
    shell.key("Home");
    shell.settle();
    assert_eq!(words(&mut shell, FIRST), ["Stop watching"]);
    assert!(ringed_in(&mut shell, &button(FIRST), tokens.focus_ring));
    assert!(words(&mut shell, SECOND).is_empty());
}

#[test]
fn the_keyboard_scrolls_the_tile_it_goes_to_into_view_whole() {
    let mut shell = Harness::with(strip(8, 2));
    let streams: Vec<String> = tiles(&mut shell)
        .into_iter()
        .filter(|id| id.starts_with("strip-stream"))
        .collect();
    assert_eq!(streams.len(), 8);
    focus(&mut shell, &button(FIRST));
    for id in &streams[1..] {
        for on in [button(id), add(id)] {
            shell.key("ArrowRight");
            shell.pass();
            assert_eq!(shell.focused(), Some(on));
            assert!(whole(&mut shell, id), "{id}");
        }
    }
    assert!(!whole(&mut shell, FIRST));
    shell.key("Home");
    shell.pass();
    assert!(whole(&mut shell, FIRST));
}

/// The keyboard is on a stream that ends: it goes to the first that is
/// watched, and to the stream itself when that has no tile any more.
#[test]
fn a_tile_that_goes_leaves_the_keyboard_to_a_stream_that_is_watched() {
    for on in [button(CAMERA), add(CAMERA)] {
        let mut shell = Harness::with(strip(3, 1));
        focus(&mut shell, &on);
        change(&mut shell, |state| state.voice_rooms[0].streams.truncate(2));
        shell.pass();
        assert_eq!(shell.focused(), Some(button(FIRST)), "{on}");
    }

    let mut shell = Harness::with(strip(2, 1));
    focus(&mut shell, &button(SECOND));
    change(&mut shell, |state| state.voice_rooms[0].streams.truncate(1));
    shell.pass();
    assert_eq!(tiles(&mut shell), ["strip-person-1", "strip-person-4"]);
    let on = shell.focused().expect("the keyboard is somewhere");
    assert!(on.starts_with("stream-"), "{on}");
    // One the keyboard was not on takes nothing.
    let mut shell = Harness::with(strip(3, 1));
    change(&mut shell, |state| state.voice_rooms[0].streams.truncate(2));
    assert_eq!(shell.focused(), None);
}

// --- More than fits ---

#[test]
fn an_arrow_stands_over_the_end_behind_which_there_is_more() {
    let mut shell = Harness::with(strip(8, 20));
    let arrows = |shell: &mut Harness| (shell.exists("strip-back"), shell.exists("strip-more"));
    assert_eq!(arrows(&mut shell), (false, true));
    let strip_at = shell.bounds("stream-strip");
    let more = shell.bounds("strip-more");
    assert_eq!(
        more,
        (X + WIDTH - 36.0, strip_at.1 + 8.0, 28.0, 28.0),
        "in the corner of the right end"
    );
    // By the width of the strip less a tile, and the arrow takes the press
    // from the tile under it.
    let showing = on_show(&shell);
    shell.click("strip-more");
    shell.pass();
    assert_eq!(on_show(&shell), showing);
    assert!(close(shell.bounds(FIRST).0, X - (WIDTH - STEP)));
    assert_eq!(arrows(&mut shell), (true, true));
    assert_eq!(shell.bounds("strip-back").0, X + 8.0);
    for _ in 0..12 {
        if shell.exists("strip-more") {
            shell.click("strip-more");
            shell.pass();
        }
    }
    assert_eq!(arrows(&mut shell), (true, false));
    let last = shell.bounds("strip-person-122");
    assert!(close(last.0 + last.2, X + WIDTH), "it stops at the end");
    assert_eq!(last.2, 176.0);
    shell.click("strip-back");
    shell.pass();
    assert_eq!(arrows(&mut shell), (true, true));
}

/// Presses the left button at `at` and draws, as often as a window does
/// between two presses.
fn press_at(shell: &mut Harness, at: (f32, f32)) {
    shell.tree.mouse_move(at.0, at.1);
    shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
    shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
    for _ in 0..3 {
        shell.pass();
    }
}

fn middle(shell: &mut Harness, id: &str) -> (f32, f32) {
    let (x, y, width, height) = shell.bounds(id);
    (x + width / 2.0, y + height / 2.0)
}

/// Whether the panel of an arrow is drawn around `at`, also one that fades.
fn arrow_drawn(shell: &mut Harness, at: (f32, f32)) -> bool {
    let panel = (at.0 - 14.0, at.1 - 14.0, 28.0, 28.0);
    shell.quads().iter().any(|quad| {
        quad.border.is_some()
            && quad.opacity > 0.0
            && (quad.x, quad.y, quad.width, quad.height) == panel
    })
}

type Window = fn(ShellState) -> Harness;

/// A window that moves as little as it can, and one whose clock stands
/// still while the arrow fades out.
const WINDOWS: [(Window, bool); 2] = [(Harness::with, false), (Harness::moving, true)];

/// The strip with the stream that is watched in a window of its own: nothing
/// is on the canvas, and a press anywhere on another tile watches it.
fn apart(mut state: ShellState) -> ShellState {
    state.watching.streams[0].popped_out = true;
    state
}

/// The left arrow is one press from the start: the second of eight streams
/// is in its own window, and 100 px are out of view.
fn near_the_start(window: Window) -> Harness {
    let mut state = apart(strip(8, 2));
    state.watching.streams[0].owner = UserId(4);
    let mut shell = window(state);
    wheel(&mut shell, (-100.0, 0.0));
    assert_eq!(shell.bounds(FIRST).0, X - 100.0);
    shell
}

/// The press that reaches an end takes the arrow away. The one that follows
/// it at once was meant for the arrow, not for the tile that lay under it.
#[test]
fn a_double_press_on_the_left_arrow_puts_no_stream_on_show() {
    for (window, moves) in WINDOWS {
        let mut shell = near_the_start(window);
        let at = middle(&mut shell, "strip-back");
        for _ in 0..3 {
            press_at(&mut shell, at);
            assert!(!shell.exists("strip-back"));
            assert!(!moves || arrow_drawn(&mut shell, at), "it fades");
            assert_eq!(shell.bounds(FIRST).0, X);
            assert_eq!(names(&shell), [0; 0]);
        }
    }
}

#[test]
fn a_double_press_on_the_right_arrow_puts_no_stream_on_show() {
    for (window, moves) in WINDOWS {
        // Everybody has a stream, so the last tile is one to press.
        let mut state = apart(strip(4, 0));
        let room = &mut state.voice_rooms[0];
        let owners: Vec<UserId> = room.streams.iter().map(|stream| stream.owner).collect();
        room.members.retain(|member| owners.contains(&member.user));
        let mut shell = window(state);
        let last = tiles(&mut shell).pop().expect("a tile");
        assert!(last.starts_with("strip-stream-"), "{last}");
        let at = middle(&mut shell, "strip-more");
        for _ in 0..3 {
            press_at(&mut shell, at);
            assert!(!shell.exists("strip-more"));
            assert!(!moves || arrow_drawn(&mut shell, at), "it fades");
            assert!(whole(&mut shell, &last));
            assert_eq!(names(&shell), [0; 0]);
        }
    }
}

/// The tile under the arrow that is gone is not dead for long.
#[test]
fn the_place_of_an_arrow_is_the_tiles_again_after_a_moment_or_when_the_pointer_leaves() {
    let mut shell = near_the_start(Harness::with);
    let at = middle(&mut shell, "strip-back");
    press_at(&mut shell, at);
    later(&mut shell);
    press_at(&mut shell, at);
    assert_eq!(names(&shell), [2], "after a moment");

    let mut shell = near_the_start(Harness::with);
    press_at(&mut shell, at);
    shell.tree.mouse_move(at.0 + 100.0, at.1);
    shell.pass();
    press_at(&mut shell, at);
    assert_eq!(names(&shell), [2], "the pointer was elsewhere");
}

/// In the smallest window an arrow still goes a whole tile on.
#[test]
fn an_arrow_goes_a_tile_at_least() {
    let mut shell = Harness::with(strip(8, 2));
    shell.tree.resize(1020, 640);
    shell.pass();
    shell.pass();
    let width = shell.bounds("stream-strip").2;
    assert_eq!(width, 412.0);
    shell.click("strip-more");
    shell.pass();
    assert!(close(shell.bounds(FIRST).0, X - STEP));
}

#[test]
fn the_wheel_scrolls_the_strip_and_nothing_brings_it_back() {
    let mut shell = Harness::with(strip(8, 20));
    // Sideways, up and down, and over an arrow as over the tiles.
    wheel(&mut shell, (-100.0, 0.0));
    assert_eq!(shell.bounds(FIRST).0, X - 100.0);
    wheel(&mut shell, (0.0, -300.0));
    assert_eq!(shell.bounds(FIRST).0, X - 400.0);
    let (x, y, width, height) = shell.bounds("strip-more");
    let at = (x + width / 2.0, y + height / 2.0);
    shell.tree.mouse_move(at.0, at.1);
    shell
        .tree
        .scroll(at.0, at.1, 0.0, -50.0, ScrollPhase::Scroll);
    shell.pass();
    assert!(close(shell.bounds(FIRST).0, X - 450.0));
    // Somebody speaks, a stream starts: it stays where the user left it.
    does(&mut shell, 3, RoomActivity::Speaking);
    change(&mut shell, |state| {
        let mut own = state.voice_rooms[0].streams[0].clone();
        own.owner = UserId(1);
        state.voice_rooms[0].streams.push(own);
    });
    assert!(close(shell.bounds(FIRST).0, X - 450.0));
}

/// Only a stream that comes on show moves the strip: as far as it takes to
/// see its tile whole.
#[test]
fn the_tile_of_the_stream_that_comes_on_show_is_scrolled_into_view() {
    let mut state = strip(8, 20);
    let (sixth, first) = {
        let streams = &state.voice_rooms[0].streams;
        (streams[5].clone(), streams[0].clone())
    };
    let view = state.watching.streams.first_mut().expect("watched");
    (view.owner, view.source) = (sixth.owner, sixth.source);
    let mut shell = Harness::with(state);
    shell.pass();
    let id = format!("strip-stream-{}-{}", sixth.owner.0, sixth.source.slug());
    let tile = shell.bounds(&id);
    assert!(close(tile.0 + tile.2, X + WIDTH), "the shortest way");
    let show = Command::WatchStream(first.owner, first.source);
    shell.model.dispatch(show);
    shell.pass();
    shell.pass();
    assert_eq!(shell.bounds(FIRST).0, X);
}

/// What is under the pointer stays there: the hand is on its way to it.
#[test]
fn the_strip_does_not_scroll_by_itself_under_the_pointer() {
    let mut shell = Harness::with(strip(8, 2));
    let streams = shell.model.snapshot().voice_rooms[0].streams.clone();
    let name = |index: usize| (streams[index].owner, streams[index].source);
    let tile = |index: usize| {
        let (owner, source) = name(index);
        format!("strip-stream-{}-{}", owner.0, source.slug())
    };
    over(&mut shell, SECOND);
    let tell = |shell: &mut Harness, command: Command| {
        shell.model.dispatch(command);
        shell.pass();
        shell.pass();
    };
    tell(&mut shell, Command::AddStream(name(6)));
    assert_eq!(shell.bounds(FIRST).0, X, "the pointer is over it");
    // Another tile of the strip is still the strip.
    over(&mut shell, FIRST);
    tell(&mut shell, Command::AddStream(name(5)));
    assert_eq!(shell.bounds(FIRST).0, X, "and moved in it");
    shell.move_to((X + 100.0, 200.0));
    assert_eq!(shell.bounds(FIRST).0, X, "nothing is made up for");
    tell(&mut shell, Command::AddStream(name(7)));
    let last = shell.bounds(&tile(7));
    assert!(close(last.0 + last.2, X + WIDTH), "the shortest way");
    // One that leaves moves nothing, nor does one that gets a window of its
    // own; one that comes back from there is on the canvas again.
    tell(&mut shell, Command::LeaveStream(name(6)));
    tell(&mut shell, Command::PopOutStream(name(0)));
    assert_eq!(shell.bounds(&tile(7)), last);
    tell(&mut shell, Command::ReturnStream(name(0)));
    assert_eq!(shell.bounds(FIRST).0, X);
}

// --- Coming and going ---

#[test]
fn a_tile_that_comes_and_one_that_goes_move_nobody_on_their_way() {
    let mut shell = Harness::moving(strip(3, 2));
    shell.settle();
    let person = shell.bounds("strip-person-1");
    // The camera ends: its owner is a person again, at once in their place,
    // while the tile still fades.
    change(&mut shell, |state| state.voice_rooms[0].streams.truncate(2));
    let ahead = shell.bounds("strip-person-1");
    assert!(close(ahead.0, person.0 - STEP), "{ahead:?}, {person:?}");
    assert!(shell.tree.has_active_timeline());
    assert!(shell.exists("strip-person-3"));
    shell.settle();
    assert_eq!(shell.bounds("strip-person-1"), ahead);

    // One that starts comes in at its place, between two others.
    change(&mut shell, |state| {
        let mut started = state.voice_rooms[0].streams[0].clone();
        started.source = StreamSource::Camera;
        state.voice_rooms[0].streams.insert(1, started);
    });
    assert!(shell.tree.has_active_timeline());
    assert_eq!(shell.bounds(SECOND).0, X + 2.0 * STEP);
    shell.settle();
    assert_eq!(
        tiles(&mut shell)[..3],
        [FIRST, "strip-stream-2-camera", SECOND]
    );
}

#[test]
fn the_second_stream_brings_the_tile_of_the_first_with_it() {
    let mut shell = Harness::with(strip(2, 1));
    change(&mut shell, |state| state.voice_rooms[0].streams.truncate(1));
    assert_eq!(tiles(&mut shell), ["strip-person-1", "strip-person-4"]);
    change(&mut shell, |state| {
        let mut second = state.voice_rooms[0].streams[0].clone();
        second.owner = UserId(4);
        state.voice_rooms[0].streams.push(second);
    });
    assert_eq!(tiles(&mut shell), [FIRST, SECOND, "strip-person-1"]);
    assert!(shell.exists(&format!("{FIRST}-watching")));
}

/// The stream on show ends: the room is back, and nothing else starts.
#[test]
fn no_strip_is_left_when_the_stream_on_show_ends() {
    let mut shell = Harness::with(strip(3, 1));
    change(&mut shell, |state| {
        state.voice_rooms[0].streams.remove(0);
        state.watching = Default::default();
    });
    assert!(!shell.exists("stream-strip"));
    assert!(shell.exists("streams-grid"));
}
