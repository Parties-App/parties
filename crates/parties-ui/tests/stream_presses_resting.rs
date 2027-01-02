//! Headless tests of a pointer that rests while what is under it changes by
//! itself: a press does what the pointer went to, or nothing, until it moves.
//! The bar of a stream on the canvas with each of its buttons, and a tile that
//! stays in its place (`stream_presses` has the tiles that move).

mod common;

use common::{Harness, on_cell, presses::*, strip};
use lurq::app::events::ScrollPhase;
use parties_ui::{
    Command,
    model::{ShellState, StreamName},
};

/// Changes the state as the owner of it does, with no press.
fn by_itself(shell: &mut Harness, change: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    change(&mut state);
    shell.model.apply(state);
    at_rest(shell);
}

/// Brings the pointer to the button `what` in the bar of `stream`, where the
/// bar has one.
fn on_bar(shell: &mut Harness, what: &str, stream: StreamName) -> Option<At> {
    let picture = strip::point(shell, &on_cell("stream-view", stream), MIDDLE);
    shell.move_to(picture);
    settle(shell);
    let id = on_cell(what, stream);
    if !shell.exists(&id) {
        return None;
    }
    let (_, _, width, _) = shell.bounds(&id);
    (width > 0.0).then(|| point_at(shell, &id))
}

fn has_a_bar(shell: &mut Harness) -> bool {
    shell.exists("stream-bar")
}

/// Presses at `at`, long after any press before, and holds the window to it
/// that nothing came of it.
fn presses_nothing(shell: &mut Harness, at: At, place: &str) {
    strip::later(shell);
    settle(shell);
    assert!(!has_a_bar(shell), "{place}: a bar");
    let before = shell.model.snapshot();
    press_here(shell, at);
    let after = shell.model.snapshot();
    assert_eq!(after.watching, before.watching, "{place}");
    assert_eq!(after.diagnostics.share, before.diagnostics.share, "{place}");
}

/// A picture ends, and the others take its room: another button is under the
/// pointer, of the same picture or of the next.
#[test]
fn a_bar_that_moves_under_a_resting_pointer_takes_no_press() {
    let mut pressed = 0;
    for (streams, size, place) in windows().filter(|(streams, ..)| [3, 6].contains(streams)) {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        for on_canvas in [2, 3] {
            let at: Vec<usize> = (0..on_canvas).collect();
            for (on, ended, what) in (0..on_canvas)
                .flat_map(|on| (0..on_canvas).map(move |ended| (on, ended)))
                .flat_map(|(on, ended)| BAR.map(|what| (on, ended, what)))
            {
                let place = format!("{place}, {what} of {on}, {ended} of {on_canvas} ends");
                anew(&mut shell, streams, &at);
                let Some(at) = on_bar(&mut shell, what, named[on]) else {
                    continue;
                };
                end(&mut shell, named[ended]);
                presses_nothing(&mut shell, at, &place);
                // It is there again once the pointer moved, however little.
                shell.move_to((at.0 + 1.0, at.1));
                settle(&mut shell);
                let there = under(&mut shell, at).map(|(id, _)| id).unwrap_or_default();
                let on_picture = there.starts_with("stream-view");
                assert_eq!(has_a_bar(&mut shell), on_picture, "{place}");
                pressed += 1;
            }
        }
    }
    assert!(pressed > 60, "{pressed} were pressed");
}

/// The bar that goes with the wait fades for a moment. A press in that moment
/// is one on what it goes from.
#[test]
fn a_bar_that_fades_from_a_resting_pointer_takes_no_press() {
    let mut pressed = 0;
    for size in SIZES {
        let mut shell = window_moving(4, &[], size, true);
        let named = shared(&shell);
        for (what, ended) in BAR.iter().flat_map(|what| [(what, 0), (what, 1)]) {
            let place = format!("{what} at {size:?}, {ended} ends");
            anew(&mut shell, 4, &[0, 1]);
            let Some(at) = on_bar(&mut shell, what, named[1 - ended]) else {
                continue;
            };
            strip::later(&mut shell);
            end(&mut shell, named[ended]);
            let before = shell.model.snapshot().watching;
            press_here(&mut shell, at);
            assert_eq!(shell.model.snapshot().watching, before, "{place}");
            pressed += 1;
        }
    }
    assert!(pressed > 4, "{pressed} were pressed");
}

/// So it is with what the pointer itself brought there, once the time of a
/// second press is over: the bar has more in it than the guard holds.
#[test]
fn a_press_brings_no_bar_under_the_pointer_that_made_it() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        for what in ["stream-back", "stream-pop-out"] {
            anew(&mut shell, streams, &[0, 1, 2]);
            let Some(at) = on_bar(&mut shell, what, named[0]) else {
                continue;
            };
            press_here(&mut shell, at);
            assert_eq!(shell.model.canvas(), named[1..3], "{place}: {what}");
            presses_nothing(&mut shell, at, &format!("{place}: {what}"));
        }
        // From the room to where the canvas has its bar.
        for what in BAR {
            anew(&mut shell, streams, &[0]);
            let Some(at) = on_bar(&mut shell, what, named[0]) else {
                continue;
            };
            anew(&mut shell, streams, &[]);
            shell.move_to(at);
            at_rest(&mut shell);
            press_here(&mut shell, at);
            if watched(&shell).is_empty() {
                continue;
            }
            presses_nothing(&mut shell, at, &format!("{place}: {what}"));
            shell.move_to((at.0 + 1.0, at.1));
            settle(&mut shell);
            assert!(has_a_bar(&mut shell), "{place}: {what}");
        }
    }
}

/// "Bring it back" pressed more often than once: the picture is where the button
/// was, and two presses there would be a double click on it.
#[test]
fn more_presses_on_bring_it_back_do_not_fill_the_screen() {
    for size in SIZES {
        let mut shell = window(4, &[0, 1], size);
        let named = shared(&shell);
        by_itself(&mut shell, |state| {
            for stream in &named[..2] {
                pops_out(state, *stream, true);
            }
        });
        let at = point_at(&mut shell, BRING_BACK);
        for _ in 0..4 {
            press_here(&mut shell, at);
        }
        let watching = shell.model.snapshot().watching;
        assert_eq!(shell.model.canvas(), named[..2], "{size:?}");
        assert_eq!(watching.full_screen, None, "{size:?}");
    }
}

/// A picture that came by itself where another one was takes no double click
/// that was meant for that one, and takes one after a move.
#[test]
fn a_picture_that_came_by_itself_takes_no_double_click() {
    for size in SIZES {
        let mut shell = window(4, &[0, 1], size);
        let named = shared(&shell);
        let at = strip::point(&mut shell, &on_cell("stream-view", named[0]), (0.4, 0.4));
        shell.move_to(at);
        settle(&mut shell);
        end(&mut shell, named[0]);
        settle(&mut shell);
        for expected in [None, Some(named[1])] {
            for _ in 0..2 {
                press_here(&mut shell, at);
            }
            let watching = shell.model.snapshot().watching;
            assert_eq!(watching.full_screen, expected, "{size:?}");
            shell.move_to((at.0 + 20.0, at.1));
            shell.move_to(at);
        }
    }
}

/// The one the pointer went to takes it, though its bar waits for a move.
#[test]
fn a_picture_takes_a_double_click_whatever_became_of_its_bar() {
    let mut shell = window(4, &[0], SIZES[0]);
    let stream = shared(&shell)[0];
    let picture = on_cell("stream-view", stream);
    let at = strip::point(&mut shell, &picture, (0.4, 0.4));
    shell.move_to(at);
    settle(&mut shell);
    by_itself(&mut shell, |state| {
        let view = state.watching.get_mut(stream).expect("watched");
        view.muted = !view.muted;
    });
    assert!(!has_a_bar(&mut shell));
    for _ in 0..2 {
        press_here(&mut shell, at);
    }
    let watching = shell.model.snapshot().watching;
    assert_eq!(watching.full_screen, Some(stream));
}

/// The window comes back from the whole screen with the pointer where the bar
/// of a cell is.
#[test]
fn a_canvas_that_comes_back_from_the_whole_screen_has_no_bar_to_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        for what in BAR {
            anew(&mut shell, streams, &[0, 1]);
            let Some(at) = on_bar(&mut shell, what, named[0]) else {
                continue;
            };
            let filled = Some(named[0].into());
            for command in [filled, None].map(Command::SetFullscreen) {
                shell.model.dispatch(command);
                settle(&mut shell);
            }
            assert!(shell.exists("room-header"), "{place}");
            presses_nothing(&mut shell, at, &format!("{place}: {what}"));
            shell.move_to((at.0 + 1.0, at.1));
            settle(&mut shell);
            assert!(has_a_bar(&mut shell), "{place}: {what}");
        }
        // And with the pointer where a tile of the strip is.
        let at = point_at(&mut shell, &button(named[1]));
        for command in [Some(named[0].into()), None].map(Command::SetFullscreen) {
            shell.model.dispatch(command);
            settle(&mut shell);
        }
        assert_eq!(said_at(&mut shell, at), None, "{place}");
        presses_nothing(&mut shell, at, &place);
    }
}

/// A cell that keeps its place goes on, whatever happens elsewhere; and one
/// whose buttons do something else by themselves does not.
#[test]
fn a_bar_that_stays_goes_on_until_its_buttons_are_others() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[0], size);
        let named = shared(&shell);
        let at = on_bar(&mut shell, "stream-mute", named[0]).expect("the bar of the only one");
        end(&mut shell, named[streams - 1]);
        settle(&mut shell);
        assert!(has_a_bar(&mut shell), "{place}");
        for ended in 1..streams {
            // The tiles of the room were drawn there before.
            anew(&mut shell, streams, &[]);
            anew(&mut shell, streams, &[0]);
            on_bar(&mut shell, "stream-mute", named[0]);
            end(&mut shell, named[ended]);
            settle(&mut shell);
            assert!(has_a_bar(&mut shell), "{place}, {ended} ends");
        }

        let sound = |state: &mut ShellState, has: bool| {
            let view = state.watching.get_mut(named[0]).expect("watched");
            view.has_sound = has;
        };
        let has = shell.first_watched().has_sound;
        by_itself(&mut shell, |state| sound(state, !has));
        presses_nothing(&mut shell, at, &place);
        shell.move_to((at.0 + 1.0, at.1));
        settle(&mut shell);
        assert!(has_a_bar(&mut shell), "{place}");
    }
}

/// "Mute" and "Diagnostics" say something else after every press, and the
/// pointer that pressed goes on. One that rests there while the keyboard or the
/// state changed them pressed nothing yet.
#[test]
fn a_button_that_was_switched_under_a_resting_pointer_takes_no_press() {
    for (streams, size, place) in windows().filter(|(streams, ..)| [3, 6].contains(streams)) {
        let mut shell = window(streams, &[], size);
        let stream = shared(&shell)[0];
        for what in ["stream-mute", "stream-diagnostics-toggle"] {
            let place = format!("{place}: {what}");
            anew(&mut shell, streams, &[0]);
            let at = on_bar(&mut shell, what, stream).expect("the bar of the only one");
            for _ in 0..2 {
                let said = said_at(&mut shell, at).expect("a button");
                let before = shell.model.snapshot().watching;
                press_here(&mut shell, at);
                assert_ne!(shell.model.snapshot().watching, before, "{place}");
                assert_ne!(said_at(&mut shell, at), Some(said), "{place}");
            }

            let switches = |state: &mut ShellState| {
                let view = state.watching.get_mut(stream).expect("watched");
                match what {
                    "stream-mute" => view.muted = !view.muted,
                    _ => view.diagnostics_open = !view.diagnostics_open,
                }
            };
            by_itself(&mut shell, switches);
            presses_nothing(&mut shell, at, &place);

            // The keyboard keeps the bar until the press.
            assert!(tab_to(&mut shell, what, stream), "{place}");
            shell.move_to((at.0 + 1.0, at.1));
            at_rest(&mut shell);
            shell.key("Enter");
            at_rest(&mut shell);
            assert!(has_a_bar(&mut shell), "{place}");
            let before = shell.model.snapshot().watching;
            press_here(&mut shell, (at.0 + 1.0, at.1));
            assert_eq!(shell.model.snapshot().watching, before, "{place}");
        }
    }
}

/// The diagnostics button on the user's own share stands among the tiles that
/// "Watch". It takes no press where it came under a pointer that rests, and
/// takes one once the pointer moved.
#[test]
fn the_button_of_the_own_share_that_comes_by_itself_takes_no_press() {
    let mut pressed = 0;
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        for watches in [false, true] {
            let place = format!("{place}, watches: {watches}");
            anew(&mut shell, streams, &[]);
            let button = own_diagnostics(share_too(&mut shell));
            let ends = *shared(&shell).last().expect("a stream");
            let before = shell.bounds(&button);
            end(&mut shell, ends);
            settle(&mut shell);
            let at = strip::point(&mut shell, &button, MIDDLE);
            if !watches && shell.bounds(&button) == before {
                continue;
            }

            // The stream that ends is the last one, on the canvas or not.
            let on_canvas: &[usize] = if watches { &[streams - 1] } else { &[] };
            anew(&mut shell, streams, on_canvas);
            share_too(&mut shell);
            shell.move_to(at);
            settle(&mut shell);
            end(&mut shell, ends);
            settle(&mut shell);
            assert!(
                matches!(said_at(&mut shell, at), Some(Does::DiagnoseShare(_, true))),
                "{place}"
            );
            presses_nothing(&mut shell, at, &place);

            shell.move_to((at.0 + 1.0, at.1));
            press_here(&mut shell, (at.0 + 1.0, at.1));
            assert!(
                shell.model.snapshot().diagnostics.share.is_some(),
                "{place}"
            );
            pressed += 1;
        }
    }
    assert!(pressed > 12, "{pressed} were pressed");
}

/// The same button says the opposite once the card it opened was closed, and
/// not by the pointer that rests on it.
#[test]
fn the_button_of_the_own_share_that_changes_by_itself_takes_no_press() {
    let mut beside_the_card = 0;
    // In the others the card lies over the button.
    let wide = (3..=8).map(|n| (n, (2560, 1440), format!("{n} streams in a wide window")));
    for (streams, size, place) in windows().chain(wide) {
        let mut shell = window(streams, &[], size);
        let button = own_diagnostics(share_too(&mut shell));
        let at = strip::point(&mut shell, &button, MIDDLE);
        shell.move_to(at);
        settle(&mut shell);
        let is_open = |shell: &Harness| shell.model.snapshot().diagnostics.share.is_some();
        press_here(&mut shell, at);
        assert!(is_open(&shell), "{place}");
        let (x, y, width, height) = shell.bounds("share-diagnostics");
        let covers = (x..x + width).contains(&at.0) && (y..y + height).contains(&at.1);
        if !covers {
            for opens in [false, true] {
                press_here(&mut shell, at);
                assert_eq!(is_open(&shell), opens, "{place}: its own press");
            }
            beside_the_card += 1;
        }
        shell.model.dispatch(Command::SetShareDiagnostics(None));
        settle(&mut shell);
        presses_nothing(&mut shell, at, &place);
        shell.move_to((at.0 + 1.0, at.1));
        press_here(&mut shell, (at.0 + 1.0, at.1));
        assert!(is_open(&shell), "{place}");
    }
    assert!(
        beside_the_card > 2,
        "{beside_the_card} were beside the card"
    );
}

/// `stream` is in a window of its own from now on, or back on the canvas.
fn pops_out(state: &mut ShellState, stream: StreamName, out: bool) {
    let view = state.watching.get_mut(stream).expect("watched");
    view.popped_out = out;
}

/// The tile stays where it is, and what its buttons do does not: "Watch"
/// takes the whole tile while nothing is on the canvas, and stands beside "Add"
/// otherwise.
#[test]
fn a_tile_whose_buttons_change_by_themselves_takes_no_press() {
    for (streams, size, place) in windows() {
        for on_canvas in [false, true] {
            let mut shell = window(streams, &[0], size);
            let named = shared(&shell);
            by_itself(&mut shell, |state| pops_out(state, named[0], !on_canvas));
            // Both are on "Watch" alone, and each on one of the two.
            for part in [0.35, 0.65] {
                let place = format!("{place}, on the canvas: {on_canvas}, at {part}");
                by_itself(&mut shell, |state| pops_out(state, named[0], !on_canvas));
                let stood = shell.bounds(&tile(named[1]));
                strip::over(&mut shell, &tile(named[1]));
                settle(&mut shell);
                let at = strip::point(&mut shell, &tile(named[1]), (part, 0.5));
                shell.move_to(at);
                strip::later(&mut shell);
                settle(&mut shell);
                assert!(said_at(&mut shell, at).is_some(), "{place}");

                by_itself(&mut shell, |state| pops_out(state, named[0], on_canvas));
                assert_eq!(shell.bounds(&tile(named[1])), stood, "{place}");
                press_here(&mut shell, at);
                assert_eq!(watched(&shell), [named[0]], "{place}");
                // Its words are others at once, for whoever moves to read.
                shell.move_to((at.0 + 1.0, at.1));
                settle(&mut shell);
                let said = said_at(&mut shell, at).expect("a button");
                let beside = !on_canvas && part > 0.5;
                let does = if beside { Does::Add } else { Does::Watch }(named[1]);
                assert_eq!(said, does, "{place}");
            }
        }
    }
}

/// A stream leaves the canvas and is shared still: the party let nobody watch
/// it any more. Its button said "Stop watching", and says "Watch".
#[test]
fn a_stream_that_leaves_the_canvas_by_itself_is_not_watched_by_the_next_press() {
    for (streams, size, place) in windows() {
        for pressed_before in [false, true] {
            let on_canvas: &[usize] = if pressed_before { &[0, 1] } else { &[0, 1, 2] };
            let mut shell = window(streams, on_canvas, size);
            let named = shared(&shell);
            let refused = named[2];
            // Right after a press that put it there, or without one.
            let at = if pressed_before {
                let at = point_at(&mut shell, &add(refused));
                press_here(&mut shell, at);
                at
            } else {
                point_at(&mut shell, &button(refused))
            };
            assert_eq!(watched(&shell), named[..3], "{place}");
            leave(&mut shell, refused);
            strip::later(&mut shell);
            settle(&mut shell);
            press_here(&mut shell, at);
            assert_eq!(watched(&shell), named[..2], "{place}");
            shell.move_to((at.0 + 1.0, at.1));
            settle(&mut shell);
            let said = said_at(&mut shell, at).expect("a button");
            press_here(&mut shell, at);
            assert_eq!(watched(&shell), said.to(&named[..2]), "{place}");
        }
    }
}

/// The tiles of the room that keep their place are what the pointer went to,
/// though another one ended.
#[test]
fn a_tile_of_the_room_that_stays_goes_on() {
    let mut stayed = 0;
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        let id = room_tile(named[0]);
        let stood = shell.bounds(&id);
        let at = point_at(&mut shell, &id);
        end(&mut shell, named[streams - 1]);
        let stays = shell.bounds(&id) == stood;
        press_here(&mut shell, at);
        let expected = if stays { &named[..1] } else { &[] };
        assert_eq!(watched(&shell), expected, "{place}, stays: {stays}");
        stayed += usize::from(stays);
    }
    assert!((4..12).contains(&stayed), "{stayed} tiles stayed");
}

/// The hand on the wheel turns the strip: what it brings is meant, also after
/// the tiles had moved by themselves.
#[test]
fn a_turn_of_the_wheel_ends_the_wait() {
    for size in SIZES {
        let mut shell = window(8, &[0], size);
        let named = shared(&shell);
        let at = point_at(&mut shell, &button(named[1]));
        end(&mut shell, named[1]);
        assert_eq!(said_at(&mut shell, at), None, "{size:?}");
        let step = -strip::STEP;
        shell
            .tree
            .scroll(at.0, at.1, step, 0.0, ScrollPhase::Scroll);
        at_rest(&mut shell);
        let said = said_at(&mut shell, at).expect("a button under the pointer");
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), said.to(&[named[0]]), "{size:?}");
        assert_eq!(watched(&shell), [named[3]], "{size:?}");
    }
}
