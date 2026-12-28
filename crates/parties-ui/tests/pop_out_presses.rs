//! Headless tests of presses while a window of a stream closes or opens under
//! the pointer or the keyboard: what lies under it then takes no second half of
//! the press, and the next press that is meant counts.
//!
//! No window opens (`common::own_window`). Where the windows are on the screen
//! is what the tests say; the toolkit says it in a real one.

mod common;

use std::time::{Duration, Instant};

use common::{
    canvas::canvas,
    on_cell,
    own_window::{Desk, MAIN},
    presses::{self, At, at_rest, button, said_at},
    strip,
};
use lurq::app::events::{MouseButton, TouchPhase};
use parties_ui::{Command, model::StreamName, view_model::watched::STAYS_OPEN};

/// A main window with `streams` streams, those at `apart` in windows of their
/// own.
fn desk(streams: usize, apart: &[usize]) -> (Desk, Vec<StreamName>) {
    let shell = canvas(streams, &[(320, 180)], (MAIN.width, MAIN.height));
    let named = shell.model.canvas();
    let mut desk = Desk::new(shell);
    // The main window is told where it is, as the toolkit does.
    desk.shell.tree.set_window_position(MAIN.x, MAIN.y);
    for index in apart {
        desk.send(Command::PopOutStream(named[*index]));
    }
    strip::later(&mut desk.shell);
    (desk, named)
}

/// Moves the window of `stream` so that the middle of its `control` lies over
/// `at` of the main window.
fn put_over(desk: &mut Desk, stream: StreamName, control: &str, at: At) {
    let window = desk.of(stream);
    window.hover();
    let (x, y) = window.middle(control);
    let corner = ((at.0 - x).round() as i32, (at.1 - y).round() as i32);
    window.tree.set_window_position(corner.0, corner.1);
    desk.pass();
}

fn press(desk: &mut Desk, at: At) {
    let tree = &mut desk.shell.tree;
    tree.mouse_down(at.0, at.1, MouseButton::Left);
    tree.mouse_up(at.0, at.1, MouseButton::Left);
    desk.pass();
}

fn watched(desk: &Desk) -> Vec<StreamName> {
    presses::watched(&desk.shell)
}

#[test]
fn the_second_press_on_a_control_does_nothing_in_the_window_under_it() {
    for control in ["pop-out-return", "pop-out-close"] {
        let (mut desk, named) = desk(4, &[0]);
        // Under the control is what stops watching another stream.
        let at = strip::point(&mut desk.shell, &button(named[2]), (0.5, 0.5));
        put_over(&mut desk, named[0], control, at);
        desk.of(named[0]).click(control);
        desk.pass();
        assert!(desk.windows.is_empty(), "{control}");
        let left = watched(&desk);
        assert!(left.contains(&named[2]));
        // The pointer is over the main window now, where the system lets it
        // know a few pixels off, and presses again and again.
        for by in [0.0, 3.0, -3.0] {
            desk.shell.move_to((at.0 + by, at.1 + by));
            press(&mut desk, (at.0 + by, at.1 + by));
            assert_eq!(watched(&desk), left, "{control}");
        }
        // Once that cannot be meant any more it is a press as any.
        strip::later(&mut desk.shell);
        desk.shell.move_to((at.0 + 1.0, at.1));
        at_rest(&mut desk.shell);
        assert!(said_at(&mut desk.shell, at).is_some(), "{control}");
        press(&mut desk, at);
        assert!(!watched(&desk).contains(&named[2]), "{control}");
    }
}

/// A pointer that goes elsewhere means what it presses there, at once.
#[test]
fn a_press_elsewhere_right_after_counts() {
    let (mut desk, named) = desk(4, &[0]);
    desk.of(named[0]).tree.set_window_position(700, 100);
    desk.pass();
    desk.of(named[0]).click_control("pop-out-return");
    desk.pass();
    let id = button(named[2]);
    let at = strip::point(&mut desk.shell, &id, (0.5, 0.5));
    desk.shell.move_to((at.0 - 3.0, at.1));
    at_rest(&mut desk.shell);
    desk.shell.move_to(at);
    at_rest(&mut desk.shell);
    assert!(!desk.shell.exists("press-shield"));
    press(&mut desk, at);
    assert!(!watched(&desk).contains(&named[2]));
}

/// Two windows that lie on each other: the lower one is not closed too.
#[test]
fn the_second_press_does_nothing_in_the_window_of_another_stream() {
    let (mut desk, named) = desk(4, &[0, 1]);
    for stream in &named[..2] {
        desk.of(*stream).tree.set_window_position(300, 200);
    }
    desk.pass();
    desk.of(named[1]).hover();
    let at = desk.of(named[0]).bounds("pop-out");
    assert_eq!((at.2, at.3), (480.0, 270.0));
    desk.of(named[0]).click_control("pop-out-close");
    desk.pass();
    assert_eq!(desk.streams(), [named[1]]);
    let lower = desk.of(named[1]);
    let at = lower.middle("pop-out-close");
    for _ in 0..2 {
        lower.click("pop-out-close");
    }
    desk.pass();
    assert_eq!(desk.streams(), [named[1]]);
    strip::later(&mut desk.shell);
    desk.of(named[1]).pass();
    desk.of(named[1]).click_here(at);
    desk.pass();
    assert!(desk.windows.is_empty());
}

/// The window opens over the button that asked for it, and the second press of
/// a double click is in it.
#[test]
fn a_window_that_opens_under_the_pointer_takes_no_second_press() {
    let (mut desk, named) = desk(3, &[0]);
    put_over(&mut desk, named[0], "pop-out-close", (700.0, 400.0));
    desk.of(named[0]).click("pop-out-return");
    desk.pass();
    assert!(desk.windows.is_empty());
    strip::later(&mut desk.shell);
    // It comes back to where it was: over the button.
    let picture = strip::point(
        &mut desk.shell,
        &on_cell("stream-view", named[0]),
        (0.5, 0.5),
    );
    desk.shell.move_to(picture);
    at_rest(&mut desk.shell);
    let at = strip::point(
        &mut desk.shell,
        &on_cell("stream-pop-out", named[0]),
        (0.5, 0.5),
    );
    // The main window is moved so that the button is where the control was.
    let place = desk.shell.model.place_of_own_window(named[0]);
    let place = place.expect("the place it had");
    desk.shell.move_to(at);
    at_rest(&mut desk.shell);
    let control = (480.0 - 25.0, 25.0);
    let corner = (
        place.x + (control.0 - at.0).round() as i32,
        place.y + (control.1 - at.1).round() as i32,
    );
    desk.shell.tree.set_window_position(corner.0, corner.1);
    desk.pass();
    press(&mut desk, at);
    let window = desk.of(named[0]);
    window.tree.mouse_move(control.0, control.1);
    window.pass();
    window.click_here(control);
    desk.pass();
    assert_eq!(desk.streams(), [named[0]], "it was closed again");
}

/// Enter goes on where the keyboard is once its window closed, for as long as
/// it is held.
#[test]
fn a_key_held_on_a_control_presses_nothing_in_the_main_window() {
    let (mut desk, named) = desk(4, &[0]);
    // The keyboard was on a picture of the main window, on its mute.
    assert!(presses::tab_to(&mut desk.shell, "stream-mute", named[1]));
    let is_muted = |desk: &Desk| {
        let watching = desk.shell.model.snapshot().watching;
        watching.get(named[1]).expect("a stream").muted
    };
    assert!(!is_muted(&desk));
    let window = desk.of(named[0]);
    window
        .tree
        .key_down("Tab".into(), "Tab".into(), false, false, false);
    window.pass();
    let enter = || ("Enter".to_owned(), "Enter".to_owned());
    let (key, code) = enter();
    window.tree.key_down(key, code, false, false, false);
    desk.pass();
    assert!(desk.windows.is_empty());
    for _ in 0..5 {
        let (key, code) = enter();
        let tree = &mut desk.shell.tree;
        tree.key_repeat(key, code, false, false, false, false);
        desk.pass();
        assert!(!is_muted(&desk));
    }
    // Let go and pressed again it means what it is on.
    let (key, code) = enter();
    desk.shell.tree.key_up(key, code, false, false, false);
    desk.shell.key("Enter");
    desk.pass();
    assert!(is_muted(&desk));
}

/// The system may tell nobody that the key came up: it went up while no window
/// of the client had the keyboard.
#[test]
fn a_key_that_came_up_unheard_presses_at_once_the_next_time() {
    let (mut desk, named) = desk(4, &[0]);
    assert!(presses::tab_to(&mut desk.shell, "stream-mute", named[1]));
    let window = desk.of(named[0]);
    for key in ["Tab", "Enter"] {
        window
            .tree
            .key_down(key.into(), key.into(), false, false, false);
        window.pass();
    }
    desk.pass();
    desk.shell.key("Enter");
    desk.pass();
    let watching = desk.shell.model.snapshot().watching;
    assert!(watching.get(named[1]).expect("a stream").muted);
}

/// The same where the stream has a window again: that one begins with no key of
/// the one before, but for what the system repeats while it is held.
#[test]
fn the_next_window_of_a_stream_begins_with_no_key_of_the_one_before() {
    let (mut desk, named) = desk(4, &[0]);
    let tab_to_its_controls = |desk: &mut Desk| {
        let window = desk.of(named[0]);
        let tree = &mut window.tree;
        tree.key_down("Tab".into(), "Tab".into(), false, false, false);
        tree.key_up("Tab".into(), "Tab".into(), false, false, false);
        window.pass();
        assert!(window.exists("pop-out-controls"));
    };
    let enter = |desk: &mut Desk, repeated: bool| {
        let window = desk.of(named[0]);
        let (key, code) = ("Enter".to_owned(), "Enter".to_owned());
        if repeated {
            let tree = &mut window.tree;
            tree.key_repeat(key, code, false, false, false, false);
        } else {
            window.tree.key_down(key, code, false, false, false);
        }
        window.pass();
        desk.pass();
    };
    tab_to_its_controls(&mut desk);
    enter(&mut desk, false);
    assert!(desk.windows.is_empty());
    strip::later(&mut desk.shell);
    desk.send(Command::PopOutStream(named[0]));
    tab_to_its_controls(&mut desk);
    for _ in 0..3 {
        enter(&mut desk, true);
        assert_eq!(desk.streams(), [named[0]], "a key that is held");
    }
    // It came up in another program, and goes down again here.
    enter(&mut desk, false);
    assert!(desk.windows.is_empty());
}

/// A finger points at nothing: its first tap in a window brings the controls,
/// the next presses, and neither reaches what lies under it.
#[test]
fn a_finger_brings_the_controls_of_a_window_before_it_presses_one() {
    let (mut desk, named) = desk(4, &[0]);
    let below = strip::point(&mut desk.shell, &button(named[2]), (0.5, 0.5));
    put_over(&mut desk, named[0], "pop-out-close", below);
    let before = watched(&desk);
    let window = desk.of(named[0]);
    let at = window.middle("pop-out-close");
    window.tree.mouse_leave_window();
    window.pass();
    assert!(!window.exists("pop-out-controls"));
    let mut taps = 0;
    while !desk.windows.is_empty() {
        let window = desk.of(named[0]);
        let shown = window.exists("pop-out-controls");
        for phase in [TouchPhase::Start, TouchPhase::End] {
            window.tree.finger(1, phase, at.0, at.1, None);
            window.pass();
        }
        desk.pass();
        assert!(shown || !desk.windows.is_empty(), "a blind press");
        taps += 1;
        assert!(taps < 3, "no tap presses");
    }
    assert_eq!(taps, 2);
    let left: Vec<StreamName> = before.into_iter().filter(|it| *it != named[0]).collect();
    assert_eq!(watched(&desk), left);
    // The third tap of a quick hand is on the main window.
    for by in [0.0, 12.0] {
        presses::tap(&mut desk.shell, (below.0 + by, below.1));
        desk.pass();
        assert_eq!(watched(&desk), left);
    }
}

/// A finger leaves no pointer behind that could leave the window.
#[test]
fn the_controls_that_a_finger_brought_go_after_a_while_and_not_under_a_mouse() {
    for mouse_comes in [false, true] {
        let (mut desk, named) = desk(2, &[0]);
        let window = desk.of(named[0]);
        for phase in [TouchPhase::Start, TouchPhase::End] {
            window.tree.finger(1, phase, 200.0, 150.0, None);
            window.pass();
        }
        assert!(window.exists("pop-out-controls"));
        if mouse_comes {
            window.tree.mouse_move(120.0, 90.0);
        }
        let then = Instant::now() + STAYS_OPEN + Duration::from_millis(50);
        window.tree.tick_timers_at(then);
        window.pass();
        assert_eq!(window.exists("pop-out-controls"), mouse_comes);
        window.tree.mouse_leave_window();
        window.pass();
        assert!(!window.exists("pop-out-controls"));
    }
}

/// Brought back by a key in its window, the main window has the keyboard where
/// it was.
#[test]
fn the_keyboard_of_the_main_window_stays_where_it_is_while_windows_close() {
    let (mut desk, named) = desk(4, &[0, 1]);
    assert!(presses::tab_to(&mut desk.shell, "stream-mute", named[2]));
    let stop = on_cell("stream-mute", named[2]);
    for (stream, key) in [(named[0], "pop-out-return"), (named[1], "pop-out-close")] {
        desk.of(stream).click_control(key);
        desk.pass();
        at_rest(&mut desk.shell);
        assert_eq!(presses::keyboard_on(&desk.shell), Some(stop.clone()));
        strip::later(&mut desk.shell);
    }
}
