//! The canvas of the fixture: the rules of the live client hold here too.

use super::*;
use crate::{
    fixtures::glass_strip,
    model::{MAX_WATCHED, PartyPlace, Place, StreamName, StreamView, Watching},
};

/// The window on Home with `count` streams in the room of the user, and the
/// names of these.
fn at_home(count: usize) -> (FixtureCore, ShellState, Vec<StreamName>) {
    let mut state = glass_strip(&Pictures::none(), count, 1);
    state.watching = Watching::default();
    let own = state.me.room.as_ref().map(|own| own.id);
    let mut rooms = state.voice_rooms.iter();
    let room = rooms.find(|room| Some(room.id) == own).expect("the room");
    let shared = room.streams.iter().map(|it| (it.owner, it.source));
    let shared: Vec<StreamName> = shared.collect();
    assert_eq!(shared.len(), count);
    let View::Party(party) = state.switcher.view else {
        panic!("the fixture opens on a party");
    };
    let mut core = FixtureCore::new();
    for command in [
        Command::ShowView(View::Home),
        Command::ShowView(View::Party(party)),
        Command::ShowRoom,
    ] {
        core.handle(&mut state, command);
    }
    (core, state, shared)
}

fn canvas(state: &ShellState) -> Vec<StreamName> {
    state.watching.on_canvas().map(StreamView::name).collect()
}

#[test]
fn a_full_canvas_comes_back_with_the_streams_there_is_room_for_and_back_goes_on() {
    let (mut core, mut state, shared) = at_home(MAX_WATCHED + 1);
    let (ninth, eight) = shared.split_last().expect("nine");
    for name in eight {
        core.handle(&mut state, Command::AddStream(*name));
    }
    assert_eq!(canvas(&state), eight);
    core.handle(&mut state, Command::WatchStream(ninth.0, ninth.1));
    core.handle(&mut state, Command::PopOutStream(*ninth));
    let mut canvases = Vec::new();
    let mut home = 0;
    for _ in 0..12 {
        core.handle(&mut state, Command::GoBack);
        match Place::of(&state) {
            Some(Place::Party(_, PartyPlace::Canvas(_))) => canvases.push(canvas(&state)),
            Some(Place::Home) => home += 1,
            _ => {}
        }
    }
    assert_eq!(canvases, [&eight[..MAX_WATCHED - 1]], "one canvas, once");
    // Before Home there is the chat the fixture opens on.
    assert_eq!(home, 1, "and on the way to where it all began, Home");
}

#[test]
fn forward_leads_to_the_stream_that_was_watched_alone_after_the_canvas_with_it() {
    let (mut core, mut state, shared) = at_home(2);
    let alone = Command::WatchStream(shared[0].0, shared[0].1);
    core.handle(&mut state, alone.clone());
    let first = state.watching.canvas;
    core.handle(&mut state, alone.clone());
    assert_eq!(state.watching.canvas, first, "no other canvas");
    core.handle(&mut state, Command::AddStream(shared[1]));
    core.handle(&mut state, alone);
    core.handle(&mut state, Command::GoBack);
    assert_eq!(canvas(&state), shared);
    core.handle(&mut state, Command::GoForward);
    assert_eq!(canvas(&state), shared[..1]);
}

#[test]
fn a_stream_that_is_not_on_the_canvas_takes_the_whole_screen_from_no_other() {
    let (mut core, mut state, shared) = at_home(4);
    for name in &shared[..3] {
        core.handle(&mut state, Command::AddStream(*name));
    }
    let [first, second, apart, unwatched] = shared[..] else {
        panic!("four streams");
    };
    core.handle(&mut state, Command::PopOutStream(apart));
    core.handle(&mut state, Command::SetStreamFullscreen(Some(first)));
    for other in [apart, unwatched] {
        core.handle(&mut state, Command::SetStreamFullscreen(Some(other)));
        assert_eq!(state.watching.full_screen, Some(first));
    }
    core.handle(&mut state, Command::SetStreamFullscreen(Some(second)));
    assert_eq!(state.watching.full_screen, Some(second));
    core.handle(&mut state, Command::SetStreamFullscreen(None));
    assert_eq!(state.watching.full_screen, None);
}

#[test]
fn a_stream_that_goes_out_leaves_the_others_where_they_are() {
    let (mut core, mut state, shared) = at_home(4);
    for name in &shared {
        core.handle(&mut state, Command::AddStream(*name));
    }
    let apart = |state: &ShellState| -> Vec<StreamName> {
        state.watching.apart().map(StreamView::name).collect()
    };
    core.handle(&mut state, Command::PopOutStream(shared[2]));
    core.handle(&mut state, Command::PopOutStream(shared[0]));
    assert_eq!(apart(&state), [shared[0], shared[2]]);
    assert_eq!(canvas(&state), [shared[1], shared[3]]);
    core.handle(&mut state, Command::ReturnStream(shared[2]));
    assert_eq!(apart(&state), [shared[0]]);
    assert_eq!(canvas(&state), shared[1..]);
}

#[test]
fn with_eight_in_windows_of_their_own_no_other_is_watched_until_they_come_back() {
    let (mut core, mut state, shared) = at_home(MAX_WATCHED + 1);
    let (ninth, eight) = shared.split_last().expect("nine");
    for name in eight {
        core.handle(&mut state, Command::AddStream(*name));
    }
    for name in eight {
        core.handle(&mut state, Command::PopOutStream(*name));
    }
    for command in [
        Command::WatchStream(ninth.0, ninth.1),
        Command::AddStream(*ninth),
    ] {
        core.handle(&mut state, command);
        assert_eq!(state.watching.apart().count(), MAX_WATCHED);
        assert_eq!(canvas(&state), []);
    }
    core.handle(&mut state, Command::ReturnStreams);
    assert_eq!(canvas(&state), eight, "where they stood");
}

#[test]
fn back_passes_a_canvas_of_which_only_what_is_on_show_is_left() {
    let (mut core, mut state, shared) = at_home(2);
    let room = Place::of(&state);
    for command in [
        Command::AddStream(shared[0]),
        Command::AddStream(shared[1]),
        Command::WatchStream(shared[1].0, shared[1].1),
        Command::AddStream(shared[0]),
        Command::PopOutStream(shared[1]),
    ] {
        core.handle(&mut state, command);
    }
    assert_eq!(canvas(&state), shared[..1]);
    core.handle(&mut state, Command::GoBack);
    assert_eq!(Place::of(&state), room);
}
