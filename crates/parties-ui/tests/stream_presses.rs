//! Headless tests of which presses on the buttons that change what is watched
//! count: a press does what its button said when it was last seen at rest, or
//! nothing. By the mouse, with 3 to 8 streams in a large and in a small window;
//! `stream_presses_resting` has what changes by itself under it on the canvas and
//! in the strip, `stream_presses_keys` the keyboard, and `stream_presses_finger`
//! the finger and the pen.

mod common;

use std::time::Instant;

use common::{Harness, presses::*, strip};
use lurq::app::events::ScrollPhase;
use parties_ui::{
    model::StreamName,
    view_model::watched::{SAME_PLACE, SECOND_PRESS},
};

/// A tile that moves under a pointer that rests is not what it pointed at.
#[test]
fn a_tile_that_comes_under_a_resting_pointer_takes_no_press() {
    for (streams, size, place) in windows() {
        for moving in [false, true] {
            let mut shell = window_moving(streams, &[0, 2], size, moving);
            // At once in all of them, and later by turns.
            let later = [60, 200, 1000][streams % 3];
            for millis in if moving { vec![0, later] } else { vec![0] } {
                let place = format!("{place}, {millis} ms, moving: {moving}");
                a_tile_comes_under_the_pointer(&mut shell, streams, &place, |shell| {
                    if moving {
                        shell.advance(millis);
                    }
                    strip::later(shell);
                });
            }
        }
    }
}

fn a_tile_comes_under_the_pointer(
    shell: &mut Harness,
    streams: usize,
    place: &str,
    wait: impl Fn(&mut Harness),
) {
    // "Stop watching" of a stream that ends.
    anew(shell, streams, &[0, 2]);
    let named = shared(shell);
    let at = point_at(shell, &button(named[0]));
    assert_eq!(said_at(shell, at), Some(Does::Stop(named[0])));
    end(shell, named[0]);
    wait(shell);
    press_here(shell, at);
    assert_eq!(watched(shell), [named[2]], "{place}");
    // It is meant once the pointer moved, however little.
    shell.move_to((at.0 + 1.0, at.1));
    settle(shell);
    let said = said_at(shell, at).expect("a button of the next tile");
    press_here(shell, at);
    assert_eq!(watched(shell), said.to(&[named[2]]), "{place}");

    // "Add" of a stream that ends.
    anew(shell, streams, &[0]);
    let at = point_at(shell, &add(named[1]));
    end(shell, named[1]);
    wait(shell);
    press_here(shell, at);
    assert_eq!(watched(shell), [named[0]], "{place}");

    // "Stop watching", and a tile comes in front.
    anew(shell, streams, &[1, 2]);
    let stream = shell.model.snapshot().voice_rooms[0].streams[0].clone();
    end(shell, named[0]);
    let at = point_at(shell, &button(named[1]));
    begin(shell, stream, 0);
    wait(shell);
    press_here(shell, at);
    assert_eq!(watched(shell), [named[1], named[2]], "{place}");
    // A tile that did not move goes on as before.
    let last = shared(shell)[streams - 1];
    let at = point_at(shell, &button(named[0]));
    end(shell, last);
    if streams > 3 {
        press_here(shell, at);
        assert_eq!(watched(shell), [named[0]], "{place}");
    }
}

/// The strip that scrolls by itself moves its tiles as well, and one that is
/// turned with the wheel does what the hand says.
#[test]
fn a_strip_that_scrolls_by_itself_brings_nothing_to_press() {
    for size in SIZES {
        // It stands at its end, and the last of its tiles goes.
        let mut shell = window(8, &[0], size);
        let named = shared(&shell);
        strip::wheel(&mut shell, (-5000.0, 0.0));
        at_rest(&mut shell);
        let at = point_at(&mut shell, &add(named[7]));
        end(&mut shell, named[7]);
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), [named[0]], "{size:?}");

        // The keyboard brings the first of them back.
        let mut shell = window(8, &[0], size);
        strip::wheel(&mut shell, (-5000.0, 0.0));
        at_rest(&mut shell);
        let at = point_at(&mut shell, &add(named[7]));
        strip::focus(&mut shell, &button(named[0]));
        at_rest(&mut shell);
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), [named[0]], "{size:?}");

        // The wheel is turned by the one who points.
        let mut shell = window(8, &[0], size);
        let at = point_at(&mut shell, &button(named[1]));
        let step = -strip::STEP;
        shell
            .tree
            .scroll(at.0, at.1, step, 0.0, ScrollPhase::Scroll);
        at_rest(&mut shell);
        let said = said_at(&mut shell, at).expect("a button under the pointer");
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), said.to(&[named[0]]), "{size:?}");
        assert_eq!(watched(&shell), [named[2]], "{size:?}");
    }
}

/// The last stream ends by itself: the tiles of the room are no more meant
/// than those of the strip. So it is with those that move in the room.
#[test]
fn the_tiles_of_the_room_that_come_by_themselves_take_no_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[0], size);
        let named = shared(&shell);
        for from in [button(named[0]), format!("{}-add", tile(named[1]))] {
            anew(&mut shell, streams, &[0]);
            let at = point_at(&mut shell, &from);
            end(&mut shell, named[0]);
            assert!(!shell.exists("stream-strip"));
            press_here(&mut shell, at);
            assert!(watched(&shell).is_empty(), "{place}");
        }
        anew(&mut shell, streams, &[]);
        let at = point_at(&mut shell, &room_tile(named[0]));
        end(&mut shell, named[0]);
        press_here(&mut shell, at);
        assert!(watched(&shell).is_empty(), "{place}");
        shell.move_to((at.0 + 1.0, at.1));
        at_rest(&mut shell);
        a_later_press_counts(&mut shell, at, &place);
    }
}

/// Nor do they right after a press that brought them.
#[test]
fn tiles_that_a_press_brought_and_that_move_then_take_no_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[1], size);
        let named = shared(&shell);
        let at = point_at(&mut shell, &button(named[1]));
        press_here(&mut shell, at);
        end(&mut shell, named[0]);
        strip::later(&mut shell);
        press_here(&mut shell, at);
        assert!(watched(&shell).is_empty(), "{place}");
        shell.move_to((at.0 + 1.0, at.1));
        a_later_press_counts(&mut shell, at, &place);

        // The press left or brought a stream, and it is the end of the only
        // one after it that brings them.
        for (on_canvas, pressed, last) in [(vec![0, 1], 0, 1), (vec![1], 0, 0)] {
            anew(&mut shell, streams, &on_canvas);
            let at = point_at(&mut shell, &button(named[pressed]));
            press_here(&mut shell, at);
            assert_eq!(watched(&shell), [named[last]], "{place}");
            end(&mut shell, named[last]);
            strip::later(&mut shell);
            press_here(&mut shell, at);
            assert!(watched(&shell).is_empty(), "{place}");
        }
    }
}

/// Nor what a key brings under a pointer that rests: the tiles of the room, or
/// the strip.
#[test]
fn what_a_key_brings_under_a_resting_pointer_takes_no_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        let named = shared(&shell);
        // Where a tile of the room is, and where one of the strip is.
        let in_room = point_at(&mut shell, &room_tile(named[0]));
        anew(&mut shell, streams, &[0]);
        let in_strip = point_at(&mut shell, &button(named[0]));
        for (at, on_canvas, from) in [
            (in_room, vec![0], button(named[0])),
            (in_strip, vec![], room_tile(named[1])),
        ] {
            anew(&mut shell, streams, &on_canvas);
            shell.move_to(at);
            at_rest(&mut shell);
            strip::focus(&mut shell, &from);
            shell.key("Enter");
            at_rest(&mut shell);
            let after = watched(&shell);
            assert_ne!(after.is_empty(), on_canvas.is_empty(), "{place}");
            press_here(&mut shell, at);
            assert_eq!(watched(&shell), after, "{place}: {from}");
            strip::later(&mut shell);
            press_here(&mut shell, at);
            assert_eq!(watched(&shell), after, "{place}: {from}, later");
            shell.move_to((at.0 + 1.0, at.1));
            a_later_press_counts(&mut shell, at, &place);
        }
        // One stream in the place of another: the way back is that one's.
        anew(&mut shell, streams, &[0]);
        shell.over_stream();
        settle(&mut shell);
        let back = strip::point(&mut shell, "stream-back", MIDDLE);
        shell.move_to(back);
        strip::focus(&mut shell, &button(named[1]));
        shell.key("Enter");
        strip::later(&mut shell);
        settle(&mut shell);
        press_here(&mut shell, back);
        assert_eq!(watched(&shell), [named[1]], "{place}");
        shell.move_to((back.0 + 1.0, back.1));
        settle(&mut shell);
        assert!(shell.exists("stream-back"), "{place}");
    }
}

/// Nor is the bar of the stream that a key brings under a pointer that still
/// rests, after the tiles there came by themselves.
#[test]
fn a_canvas_under_a_resting_pointer_has_no_bar_to_press() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[1], size);
        let named = shared(&shell);
        let stream = shell.model.snapshot().voice_rooms[0].streams[0].clone();
        shell.over_stream();
        settle(&mut shell);
        let back = strip::point(&mut shell, "stream-back", MIDDLE);
        anew(&mut shell, streams, &[]);
        shell.move_to(back);
        end(&mut shell, named[0]);
        begin(&mut shell, stream, 0);
        strip::focus(&mut shell, &room_tile(named[1]));
        shell.key("Enter");
        strip::later(&mut shell);
        settle(&mut shell);
        assert!(!shell.exists("stream-back"), "{place}");
        press_here(&mut shell, back);
        assert_eq!(watched(&shell), [named[1]], "{place}");
        shell.move_to((back.0 + 1.0, back.1));
        settle(&mut shell);
        a_later_press_counts(&mut shell, back, &place);
        assert!(watched(&shell).is_empty(), "{place}");
    }
}

/// Presses twice at `at` and returns what the first one left.
fn twice(shell: &mut Harness, at: At, place: &str) -> Vec<StreamName> {
    press_here(shell, at);
    let (after, canvas) = (watched(shell), shell.model.canvas());
    for _ in 0..3 {
        press_here(shell, at);
        assert_eq!(watched(shell), after, "{place}: at {at:?}");
        // Nor did it go into a window of its own.
        assert_eq!(shell.model.canvas(), canvas, "{place}: at {at:?}");
    }
    after
}

/// What is under the pointer says what the next press does, once the time of
/// a second one is over.
fn a_later_press_counts(shell: &mut Harness, at: At, place: &str) {
    strip::later(shell);
    at_rest(shell);
    let (before, said) = (watched(shell), said_at(shell, at));
    press_here(shell, at);
    let expected = said.map_or(before.clone(), |does| does.to(&before));
    assert_eq!(watched(shell), expected, "{place}: {said:?} at {at:?}");
}

#[test]
fn a_double_press_from_the_strip_or_the_bar_to_the_room_is_one() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        for last in 0..3 {
            for back in [false, true] {
                anew(&mut shell, streams, &[last]);
                let named = shared(&shell);
                if back {
                    shell.over_stream();
                }
                let id = if back {
                    shell.name("stream-back")
                } else {
                    button(named[last])
                };
                if !shell.exists(&id) {
                    continue;
                }
                let at = point_at(&mut shell, &id);
                assert_eq!(said_at(&mut shell, at), Some(Does::Stop(named[last])));
                let after = twice(&mut shell, at, &format!("{place}, back: {back}"));
                assert_eq!(after, []);
                a_later_press_counts(&mut shell, at, &place);
            }
        }
    }
}

#[test]
fn a_double_press_from_the_room_to_the_strip_is_one() {
    for (streams, size, place) in windows() {
        let mut shell = window(streams, &[], size);
        for index in 0..streams {
            // All over the tiles, for something else is over each part.
            let first = [(0.1, 0.1), (0.3, 0.6), (0.5, 0.5)][index % 3];
            for (along, down) in [first, [(0.7, 0.9), (0.9, 0.97)][index % 2]] {
                anew(&mut shell, streams, &[]);
                let stream = shared(&shell)[index];
                let at = strip::point(&mut shell, &room_tile(stream), (along, down));
                let stage = shell.bounds("room");
                if at.1 > stage.1 + stage.3 - 20.0 {
                    continue;
                }
                shell.move_to(at);
                let after = twice(&mut shell, at, &place);
                assert_eq!(after, [stream], "{place}");
                a_later_press_counts(&mut shell, at, &place);
            }
        }
    }
}

/// The guard is for one place and one moment.
#[test]
fn a_press_in_another_place_counts_at_once() {
    for size in SIZES {
        let mut shell = window(8, &[0], size);
        let named = shared(&shell);
        for stream in &named[1..3] {
            turn_to(&mut shell, *stream);
            strip::over(&mut shell, &tile(*stream));
            at_rest(&mut shell);
            shell.click(&add(*stream));
            at_rest(&mut shell);
        }
        assert_eq!(watched(&shell), named[..3]);

        // The pointer trembles, and then goes a little further.
        let at = point_at(&mut shell, &button(named[1]));
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), [named[0], named[2]]);
        shell.move_to((at.0 + SAME_PLACE, at.1));
        press_here(&mut shell, (at.0 + SAME_PLACE, at.1));
        assert_eq!(watched(&shell), [named[0], named[2]]);
        let at = strip::point(&mut shell, &button(named[1]), MIDDLE);
        shell.move_to((at.0 - 2.0 * SAME_PLACE, at.1));
        shell.move_to(at);
        press_here(&mut shell, at);
        assert_eq!(watched(&shell), [named[1]]);
    }
}

/// A press that did nothing does not put off the next one that counts. All of
/// them are in the very same place: elsewhere a press counts at once.
#[test]
fn a_press_that_does_not_count_starts_no_time_anew() {
    let mut shell = window(5, &[0, 1], SIZES[0]);
    let named = shared(&shell);
    let on_button = point_at(&mut shell, &button(named[1]));
    // Where "Watch" is, once "Add" stands beside it.
    let (_, _, width, _) = shell.bounds(&button(named[1]));
    let at = (on_button.0 - 0.2 * width, on_button.1);
    shell.move_to(at);
    press_here(&mut shell, at);
    assert_eq!(watched(&shell), [named[0]]);
    let pressed = Instant::now();
    press_here(&mut shell, at);
    assert_eq!(watched(&shell), [named[0]]);
    // Nothing is drawn in between, which takes time of its own.
    shell.tree.tick_timers_at(pressed + SECOND_PRESS);
    press_here(&mut shell, at);
    assert_eq!(watched(&shell), [named[1]]);
}
