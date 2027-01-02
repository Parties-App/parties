//! Headless tests of whom the streams take the keyboard from when they move it by
//! themselves: from nobody. What lies over the place keeps it, and so does what
//! has it beside the streams, and the way back is forgotten then.

mod common;

use std::sync::Arc;

use common::canvas::{canvas, canvas_in, resize, send};
use common::{Harness, on_cell, presses::*, strip::focus};
use parties_ui::fixtures::{self, MIXED, Pictures};
use parties_ui::model::{ShellState, StreamName, StreamView};
use parties_ui::{Command, ShellModel};

const WIDE: (u32, u32) = (1440, 900);
const LEAST: (u32, u32) = (1020, 640);

type Opens = fn(&mut Harness);

fn set(shell: &mut Harness, change: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    change(&mut state);
    shell.model.apply(state);
    settle(shell);
}

/// A join link was opened.
fn joins(shell: &mut Harness) {
    let join = fixtures::glass_join(&Pictures::none()).join;
    set(shell, |state| state.join = join);
}

/// The key of a party is to be checked.
fn checks_a_key(shell: &mut Harness) {
    let trust = fixtures::glass_trust(&Pictures::none()).trust;
    set(shell, |state| state.trust = trust);
}

/// A party has another key.
fn warns_of_a_key(shell: &mut Harness) {
    let trust = fixtures::glass_key_changed(&Pictures::none()).trust;
    set(shell, |state| state.trust = trust);
}

fn asks_for_a_name(shell: &mut Harness) {
    send(shell, Command::AskCreateChannel { voice: false });
    settle(shell);
}

const DIALOGS: [(Opens, &str); 4] = [
    (joins, "join-code-input"),
    (checks_a_key, "trust-cancel"),
    (warns_of_a_key, "trust-disconnect"),
    (asks_for_a_name, "prompt-name-input"),
];

fn close_dialogs(shell: &mut Harness) {
    set(shell, |state| {
        (state.join, state.trust, state.prompt) = (None, None, None);
    });
}

/// How the whole screen of a stream ends.
#[derive(Clone, Copy, Debug)]
enum Ends {
    /// The stream ends by itself.
    Stream,
    /// Something in the window asks for it.
    Command,
}

impl Ends {
    const ALL: [Self; 2] = [Self::Stream, Self::Command];

    fn happens(self, shell: &mut Harness, stream: StreamName) {
        match self {
            Self::Stream => end(shell, stream),
            Self::Command => send(shell, Command::SetFullscreen(None)),
        }
        settle(shell);
        assert_eq!(shell.model.full_screen(), None);
    }
}

fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..80 {
        if keyboard_on(shell).as_deref() == Some(id) {
            return;
        }
        shell.key("Tab");
        shell.pass();
    }
    panic!("Tab does not come to {id}");
}

/// Goes with Tab to the control `what` of `stream`.
fn tab_on(shell: &mut Harness, what: &str, stream: StreamName) {
    if shell.model.canvas().len() > 1 {
        focus(shell, &picture_stop(stream));
    }
    tab_to(shell, &on_cell(what, stream));
}

/// One of `count` streams on the whole screen, which a key on its button put
/// there.
fn on_the_whole_screen(moving: bool, count: usize) -> (Harness, StreamName) {
    let mut shell = canvas_in(moving, count, &MIXED[..1], WIDE);
    let stream = *shell.model.canvas().last().expect("one");
    tab_on(&mut shell, "stream-fullscreen", stream);
    shell.key("Enter");
    settle(&mut shell);
    assert_eq!(shell.model.full_screen(), Some(stream.into()));
    (shell, stream)
}

/// The last thing the user did was a key.
fn a_key(shell: &mut Harness) {
    shell.keys("Shift", true);
    settle(shell);
}

#[test]
fn the_end_of_the_whole_screen_takes_the_keyboard_from_no_dialog() {
    for moving in [false, true] {
        for count in [1, 3] {
            for (opens, field) in DIALOGS {
                for ends in Ends::ALL {
                    let (mut shell, stream) = on_the_whole_screen(moving, count);
                    opens(&mut shell);
                    a_key(&mut shell);
                    let what = format!("{field}, {ends:?} of {count}");
                    assert_eq!(keyboard_on(&shell).as_deref(), Some(field), "{what}");
                    ends.happens(&mut shell, stream);
                    assert_eq!(keyboard_on(&shell).as_deref(), Some(field), "{what}");
                    assert!(shell.ringed(), "{what}");
                    // The way back does not wait for the dialog to go.
                    close_dialogs(&mut shell);
                    assert_eq!(keyboard_on(&shell), None, "{what}");
                }
            }
        }
    }
}

#[test]
fn the_end_of_the_whole_screen_leads_no_keyboard_behind_an_open_menu() {
    for moving in [false, true] {
        for count in [1, 3] {
            for ends in Ends::ALL {
                let (mut shell, stream) = on_the_whole_screen(moving, count);
                send(&mut shell, Command::ToggleStreamMenu);
                a_key(&mut shell);
                let on = keyboard_on(&shell);
                assert!(shell.model.snapshot().over_place().is_some());
                ends.happens(&mut shell, stream);
                assert_eq!(keyboard_on(&shell), on, "{ends:?} of {count}");
            }
        }
    }
}

/// The chat takes the place of the room, and the user writes in it.
#[test]
fn the_end_of_the_whole_screen_takes_the_keyboard_from_no_text_field() {
    for moving in [false, true] {
        for count in [1, 3] {
            for ends in Ends::ALL {
                let (mut shell, stream) = on_the_whole_screen(moving, count);
                send(&mut shell, Command::ShowChat);
                settle(&mut shell);
                focus(&mut shell, "composer-input");
                a_key(&mut shell);
                assert_eq!(shell.focused().as_deref(), Some("composer-input"));
                ends.happens(&mut shell, stream);
                let on = shell.focused();
                assert_eq!(on.as_deref(), Some("composer-input"), "{ends:?} of {count}");
            }
        }
    }
}

/// Where the user went on after a key, before the party answered it.
#[derive(Clone, Copy, Debug)]
enum WentOn {
    Nowhere,
    ToAField,
    ToADialog,
}

/// The state `shown` in a window whose owner answers nothing by itself.
fn unanswered(shown: ShellState, moving: bool) -> Harness {
    let model = ShellModel::with_handler(shown, Arc::new(|_: &ShellModel, _: Command| {}));
    let mut shell = Harness::on_model_in(model, moving, WIDE);
    settle(&mut shell);
    shell
}

/// Enter goes down, the user goes on, and then `streams` are watched. Returns what
/// has the keyboard.
fn answered_late(shell: &mut Harness, to: WentOn, streams: &[StreamName]) -> Option<String> {
    shell.key("Enter");
    settle(shell);
    match to {
        WentOn::Nowhere => {}
        WentOn::ToAField => focus(shell, "member-search"),
        WentOn::ToADialog => joins(shell),
    }
    set(shell, |state| {
        let view = state.watching.streams[0].clone();
        let views = streams.iter().map(|(owner, source)| StreamView {
            owner: *owner,
            source: *source,
            ..view.clone()
        });
        state.watching.streams = views.collect();
    });
    assert_eq!(shell.model.canvas(), streams);
    keyboard_on(shell)
}

/// The strip brings the keyboard to the stream a key put on the canvas or took
/// from it, and the room to its tile, unless the user went on meanwhile.
#[test]
fn what_a_key_made_of_the_streams_takes_the_keyboard_from_nobody() {
    for moving in [false, true] {
        for (to, expected) in [
            (WentOn::Nowhere, None),
            (WentOn::ToAField, Some("member-search")),
            (WentOn::ToADialog, Some("join-code-input")),
        ] {
            let shown = window(3, &[0], WIDE).model.snapshot();
            let mut shell = unanswered(shown, moving);
            let added = shared(&shell)[1];
            focus(&mut shell, &button(added));
            let on = answered_late(&mut shell, to, &[added]);
            let expected_there = expected.map_or_else(|| button(added), str::to_owned);
            assert_eq!(on, Some(expected_there), "the strip, {to:?}");

            let shown = canvas(1, &MIXED[..1], WIDE).model.snapshot();
            let mut shell = unanswered(shown, moving);
            let stream = shell.model.canvas()[0];
            tab_on(&mut shell, "stream-back", stream);
            let on = answered_late(&mut shell, to, &[]).unwrap_or_default();
            match expected {
                Some(expected) => assert_eq!(on, expected, "the room, {to:?}"),
                None => assert!(on.starts_with(&room_tile(stream)), "{on} is not its tile"),
            }
        }
    }
}

/// The button that was pressed fades still while its stream has a tile again.
#[test]
fn from_a_button_that_fades_the_keyboard_goes_to_the_tile_all_the_same() {
    let mut shell = window_moving(1, &[0], WIDE, true);
    let stream = shell.model.canvas()[0];
    tab_on(&mut shell, "stream-back", stream);
    settle(&mut shell);
    shell.key("Enter");
    for _ in 0..4 {
        shell.advance(20);
    }
    let on = keyboard_on(&shell).unwrap_or_default();
    assert!(on.starts_with(&room_tile(stream)), "{on:?} is not its tile");
}

/// A picture, a tile, or a control goes in the same moment in which a dialog
/// opens.
#[test]
fn what_goes_as_a_dialog_opens_takes_the_keyboard_from_nobody() {
    for moving in [false, true] {
        let prompt = |shell: &Harness| {
            shell
                .model
                .dispatch(Command::AskCreateChannel { voice: false });
        };
        let in_the_dialog = |shell: &mut Harness, what: &str| {
            settle(shell);
            let on = shell.focused();
            assert_eq!(on.as_deref(), Some("prompt-name-input"), "{what}");
        };
        // The picture, beside others and alone.
        for count in [1, 3] {
            let mut shell = canvas_in(moving, count, &MIXED[..1], WIDE);
            let stream = shell.model.canvas()[0];
            tab_on(&mut shell, "stream-mute", stream);
            prompt(&shell);
            end(&mut shell, stream);
            in_the_dialog(&mut shell, "a picture");
        }
        // The tile in the strip.
        let mut shell = window_moving(3, &[0], WIDE, moving);
        let goes = shared(&shell)[1];
        focus(&mut shell, &button(goes));
        a_key(&mut shell);
        prompt(&shell);
        end(&mut shell, goes);
        in_the_dialog(&mut shell, "a tile");
        // The slider of a bar, by the size of the cell and by the sound.
        for by_size in [true, false] {
            let mut shell = canvas_in(moving, 4, &MIXED[..1], WIDE);
            let stream = shell.model.canvas()[1];
            focus(&mut shell, &picture_stop(stream));
            let slider = format!("{}-slider", on_cell("stream-volume", stream));
            tab_to(&mut shell, &slider);
            prompt(&shell);
            if by_size {
                resize(&mut shell, LEAST);
            } else {
                set(&mut shell, |state| {
                    for view in &mut state.watching.streams {
                        view.has_sound = false;
                    }
                });
            }
            in_the_dialog(&mut shell, "a control");
        }
    }
}

/// The mouse was used on the whole screen last: it let the keyboard go.
#[test]
fn the_last_stream_that_ends_after_a_press_brings_no_keyboard_to_the_room() {
    for moving in [false, true] {
        let (mut shell, stream) = on_the_whole_screen(moving, 1);
        shell.move_to((400.0, 400.0));
        settle(&mut shell);
        shell.click("stream-mute");
        settle(&mut shell);
        assert_eq!(shell.model.full_screen(), Some(stream.into()));
        end(&mut shell, stream);
        settle(&mut shell);
        assert!(shell.model.canvas().is_empty());
        assert_eq!(keyboard_on(&shell), None);
    }
}

/// A key on the button of the whole screen that stops the stream: the keyboard
/// goes along to its tile, not to where it was on the canvas.
#[test]
fn from_the_whole_screen_a_stop_leads_the_keyboard_to_the_tile_of_the_stream() {
    for moving in [false, true] {
        for count in 1..=3 {
            let (mut shell, stream) = on_the_whole_screen(moving, count);
            tab_to(&mut shell, "stream-back");
            shell.key("Enter");
            settle(&mut shell);
            assert!(!shell.model.canvas().contains(&stream));
            let on = keyboard_on(&shell).unwrap_or_default();
            if count == 1 {
                assert!(on.starts_with(&room_tile(stream)), "{on} is not its tile");
            } else {
                assert_eq!(on, button(stream), "of {count}");
            }
        }
    }
}

/// The keyboard went on from the control: the way back leads to where it was
/// last.
#[test]
fn after_the_whole_screen_the_keyboard_is_on_the_picture_it_had_gone_on_to() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 3, &MIXED[..1], WIDE);
        let stream = shell.model.canvas()[1];
        tab_on(&mut shell, "stream-mute", stream);
        focus(&mut shell, &picture_stop(stream));
        shell.key("Enter");
        settle(&mut shell);
        assert_eq!(shell.model.full_screen(), Some(stream.into()));
        shell.key("Escape");
        settle(&mut shell);
        assert_eq!(keyboard_on(&shell), Some(picture_stop(stream)));
    }
}

/// A press leaves the focus on the slider, but the keyboard is not in use
/// there: when the slider goes, it is brought to nothing.
#[test]
fn a_control_that_goes_after_a_press_leads_no_keyboard_to_the_picture() {
    for moving in [false, true] {
        for count in [1, 2] {
            let mut shell = canvas_in(moving, count, &MIXED[..1], WIDE);
            let stream = shell.model.canvas()[0];
            let (x, y, width, height) = shell.bounds(&on_cell("stream-view", stream));
            shell.move_to((x + width * 0.4, y + height * 0.5));
            settle(&mut shell);
            shell.click(&format!("{}-slider", on_cell("stream-volume", stream)));
            settle(&mut shell);
            set(&mut shell, |state| {
                for view in &mut state.watching.streams {
                    view.has_sound = false;
                }
            });
            assert!(!shell.ringed(), "of {count}");
            let on = keyboard_on(&shell).unwrap_or_default();
            assert_ne!(on, picture_stop(stream));
            assert_ne!(on, canvas_stop(&shell, stream));
        }
    }
}

/// The mouse was on the slider before that. A keyboard that comes into the bar by
/// itself is in use there all the same: when the other picture is back, Tab goes on
/// in this bar.
#[test]
fn a_press_of_before_does_not_count_when_the_keyboard_comes_into_the_bar() {
    for moving in [false, true] {
        let mut shell = canvas_in(moving, 2, &MIXED[..1], WIDE);
        let named = shell.model.canvas();
        let (x, y, width, height) = shell.bounds(&on_cell("stream-view", named[1]));
        shell.move_to((x + width * 0.4, y + height * 0.5));
        settle(&mut shell);
        shell.click(&format!("{}-slider", on_cell("stream-volume", named[1])));
        settle(&mut shell);
        // The bar goes with the pointer, and hears no Tab then.
        shell.move_to((1.0, 1.0));
        focus(&mut shell, &picture_stop(named[0]));
        settle(&mut shell);
        let bar = on_cell("stream-bar", named[1]);
        assert!(shell.tree.get_element_by_id(&bar).is_none());
        tab_to(&mut shell, &on_cell("stream-mute", named[0]));
        let in_a_window = |shell: &mut Harness, is: bool| {
            set(shell, |state| state.watching.streams[0].popped_out = is);
        };
        in_a_window(&mut shell, true);
        let first = canvas_stop(&shell, named[1]);
        assert_eq!(keyboard_on(&shell).as_ref(), Some(&first));
        in_a_window(&mut shell, false);
        assert_eq!(shell.model.canvas(), named);
        assert_eq!(keyboard_on(&shell), Some(first));
        shell.key("Tab");
        settle(&mut shell);
        let next = on_cell("stream-mute", named[1]);
        assert_eq!(keyboard_on(&shell), Some(next));
    }
}
