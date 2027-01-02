//! Headless tests of what the last press and the last move are worth for what
//! comes after them on the canvas: how long a press answers for what it
//! brought, that a move ends it, what a tap elsewhere closes, and which buttons
//! wait when only the bar of a stream changed (`stream_presses` and the files
//! beside it have the presses themselves).

mod common;

use common::{Harness, on_cell, presses::*, strip};
use parties_ui::{
    Command,
    fixtures::{self, Pictures},
    model::{CameraInset, Corner, ShellState, StreamName, StreamView},
};

/// Changes the state as the owner of it does, with no press.
fn by_itself(shell: &mut Harness, change: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    change(&mut state);
    shell.model.apply(state);
    at_rest(shell);
}

fn view(state: &mut ShellState, stream: StreamName) -> &mut StreamView {
    state.watching.get_mut(stream).expect("watched")
}

fn dispatch(shell: &mut Harness, command: Command) {
    shell.model.dispatch(command);
    settle(shell);
}

fn close_button(stream: StreamName) -> String {
    format!("{}-close", on_cell("stream-diagnostics", stream))
}

fn is_open(shell: &Harness, stream: StreamName) -> bool {
    let view = shell.model.watched(stream);
    view.expect("watched").diagnostics_open
}

/// Two screens on the canvas, one with its card.
fn with_a_card() -> (Harness, StreamName, StreamName) {
    let state = fixtures::glass_canvas(&Pictures::none(), 3);
    let mut shell = Harness::with(state);
    settle(&mut shell);
    let named = shell.model.canvas();
    dispatch(&mut shell, Command::LeaveStream(named[2]));
    dispatch(&mut shell, Command::SetStreamDiagnostics(named[0], true));
    (shell, named[0], named[1])
}

/// The card is what it was and where it was when only the bar has other
/// buttons: its own button goes on under a pointer that rests on it.
#[test]
fn the_card_closes_under_a_resting_pointer_whatever_became_of_the_bar() {
    type Change = fn(&mut ShellState, StreamName, StreamName);
    let changes: [(&str, Change); 3] = [
        ("the sound", |state, stream, _| {
            let view = view(state, stream);
            view.has_sound = !view.has_sound;
        }),
        ("a camera", |state, stream, _| {
            view(state, stream).camera = Some(CameraInset {
                hidden: true,
                corner: Corner::BottomLeft,
            });
        }),
        // It is the last stream that is watched: the way back leads to the room.
        ("the way back", |state, _, other| {
            state.watching.retain(|view| view.name() != other);
        }),
    ];
    for (what, change) in changes {
        let (mut shell, stream, other) = with_a_card();
        if what == "the way back" {
            // Its cell stays: the other one is in a window of its own.
            dispatch(&mut shell, Command::PopOutStream(other));
        }
        let at = point_at(&mut shell, &close_button(stream));
        by_itself(&mut shell, |state| change(state, stream, other));
        strip::later(&mut shell);
        assert!(!shell.exists("stream-bar"), "{what}: the bar waits");
        press_here(&mut shell, at);
        assert!(!is_open(&shell, stream), "{what}: the card stays open");
    }
}

/// One that came or moved under the pointer is nothing it went to.
#[test]
fn a_card_that_came_under_a_resting_pointer_waits_for_a_move() {
    let closes = |shell: &mut Harness, at: At, stream: StreamName, what: &str| {
        strip::later(shell);
        press_here(shell, at);
        assert!(is_open(shell, stream), "{what}: nobody went there");
        shell.move_to((at.0 + 1.0, at.1));
        press_here(shell, (at.0 + 1.0, at.1));
        assert!(!is_open(shell, stream), "{what}: after a move");
    };
    // It comes by itself.
    let (mut shell, stream, _) = with_a_card();
    let at = point_at(&mut shell, &close_button(stream));
    by_itself(&mut shell, |state| {
        view(state, stream).diagnostics_open = false
    });
    shell.move_to((at.0 + 1.0, at.1));
    let at = (at.0 + 1.0, at.1);
    by_itself(&mut shell, |state| {
        view(state, stream).diagnostics_open = true
    });
    closes(&mut shell, at, stream, "it came");

    // The other stream goes, and its cell takes the canvas: the card is
    // elsewhere, under a pointer that rests there.
    let (mut shell, stream, other) = with_a_card();
    dispatch(&mut shell, Command::LeaveStream(other));
    let at = strip::point(&mut shell, &close_button(stream), MIDDLE);
    let (mut shell, stream, other) = with_a_card();
    shell.move_to(at);
    settle(&mut shell);
    end(&mut shell, other);
    assert_eq!(strip::point(&mut shell, &close_button(stream), MIDDLE), at);
    closes(&mut shell, at, stream, "it moved");
}

/// The picture is there because of this pointer, for as long as it rests: a
/// double click fills the screen also when it took its time.
#[test]
fn a_picture_the_pointer_brought_takes_a_double_click_later_in_place() {
    for size in SIZES {
        let mut shell = window(4, &[], size);
        let named = shared(&shell);
        let at = strip::point(&mut shell, &room_tile(named[0]), MIDDLE);
        shell.move_to(at);
        settle(&mut shell);
        press_here(&mut shell, at);
        assert_eq!(shell.model.canvas(), [named[0]], "{size:?}");
        strip::later(&mut shell);
        settle(&mut shell);
        assert_eq!(picture_at(&mut shell, at), Some(named[0]), "{size:?}");
        for _ in 0..2 {
            press_here(&mut shell, at);
        }
        assert_eq!(shell.model.full_screen(), Some(named[0].into()), "{size:?}");
    }
}

/// The header of the room opens nothing itself, and a tap there is beside what
/// is open all the same.
#[test]
fn a_tap_on_what_opens_nothing_closes_what_is_open() {
    let mut shell = window(5, &[0], SIZES[0]);
    let named = shared(&shell);
    let header = strip::point(&mut shell, "room-header", MIDDLE);
    let beside = strip::point(&mut shell, &tile(named[1]), (0.5, 0.95));
    tap(&mut shell, beside);
    let words = |shell: &mut Harness| strip::words(shell, &tile(named[1]));
    assert_eq!(words(&mut shell), ["Watch", "Add"]);
    tap(&mut shell, header);
    assert!(words(&mut shell).is_empty(), "the tile is still open");

    let picture = strip::point(&mut shell, &on_cell("stream-view", named[0]), (0.5, 0.6));
    strip::later(&mut shell);
    tap(&mut shell, picture);
    assert!(shell.exists("stream-bar"));
    tap(&mut shell, header);
    assert!(!shell.exists("stream-bar"), "the bar is still open");
}

/// A finger that comes down again meets what it saw: buttons that became others
/// go, and the next tap brings them.
#[test]
fn a_bar_a_finger_opened_goes_when_its_buttons_become_others() {
    let mut shell = window(5, &[0, 1], SIZES[0]);
    let named = shared(&shell);
    let at = strip::point(&mut shell, &on_cell("stream-view", named[0]), (0.5, 0.6));
    let bar = on_cell("stream-bar", named[0]);
    tap(&mut shell, at);
    assert!(shell.exists(&bar));
    // Something about another stream is nothing to it.
    by_itself(&mut shell, |state| view(state, named[1]).has_sound = false);
    assert!(shell.exists(&bar));
    by_itself(&mut shell, |state| view(state, named[0]).has_sound = false);
    assert!(!shell.exists(&bar));
    strip::later(&mut shell);
    tap(&mut shell, at);
    assert!(shell.exists(&bar));
}

/// The press of the mouse is no answer for what a key brought right after it.
#[test]
fn what_a_key_brings_after_a_press_is_not_the_pointers() {
    let mut shell = window(4, &[0, 1], SIZES[0]);
    let named = shared(&shell);
    // The mouse takes one off: the other is under it, for this very press.
    let at = strip::point(&mut shell, &on_cell("stream-view", named[0]), MIDDLE);
    shell.move_to(at);
    settle(&mut shell);
    let back = point_at(&mut shell, &on_cell("stream-back", named[0]));
    press_here(&mut shell, back);
    assert_eq!(shell.model.canvas(), [named[1]]);
    assert_eq!(picture_at(&mut shell, back), Some(named[1]));
    // A key puts another one there within the half second.
    strip::focus(&mut shell, &button(named[2]));
    key_down(&mut shell, "Enter");
    key_up(&mut shell, "Enter");
    assert_eq!(shell.model.canvas(), [named[2]]);
    assert_eq!(picture_at(&mut shell, back), Some(named[2]));
    strip::later(&mut shell);
    settle(&mut shell);
    for _ in 0..2 {
        press_here(&mut shell, back);
    }
    assert_eq!(shell.model.full_screen(), None, "nobody went to it");
}

/// The way back from the whole screen is a button that changes nothing the bar
/// of the picture offers. The pointer moves on to "Mute" then, and what the
/// state makes of that is no answer to the press any more.
#[test]
fn a_move_ends_what_a_press_answers_for() {
    for what in ["stream-mute", "stream-diagnostics-toggle"] {
        let mut shell = window(4, &[0, 1], SIZES[0]);
        let stream = shared(&shell)[0];
        dispatch(&mut shell, Command::SetFullscreen(Some(stream.into())));
        let leave = point_at(&mut shell, "stream-fullscreen");
        press_here(&mut shell, leave);
        assert_eq!(shell.model.full_screen(), None);
        settle(&mut shell);
        let picture = strip::point(&mut shell, &on_cell("stream-view", stream), MIDDLE);
        shell.move_to(picture);
        settle(&mut shell);
        let at = point_at(&mut shell, &on_cell(what, stream));
        by_itself(&mut shell, |state| match what {
            "stream-mute" => view(state, stream).muted = true,
            _ => view(state, stream).diagnostics_open = true,
        });
        let before = shell.model.snapshot().watching;
        press_here(&mut shell, at);
        let after = shell.model.snapshot().watching;
        assert_eq!(after, before, "{what}: nobody meant the other thing");
    }
}
