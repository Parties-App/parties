//! The canvas as a place: what changes it, and what a way back makes of
//! streams that ended meanwhile.

use super::*;
use crate::model::MAX_WATCHED;

const ANNA: u64 = 21;
const MARC: u64 = 22;

const fn screen_of(owner: u64) -> crate::model::StreamName {
    (UserId(owner), StreamSource::Screen)
}

/// The first party of [`two_parties`], in whose room these share a screen.
fn shared_by(owners: &[u64]) -> Sources {
    let mut sources = two_parties();
    let tracks = (9..).zip(owners);
    let streams = tracks.map(|(track, owner)| stream(track, *owner, VideoKind::Screen));
    in_lobby(data(&mut sources), vec![], streams.collect());
    sources
}

fn watched(view: &ViewState) -> Vec<u64> {
    view.watched
        .on_canvas()
        .map(|stream| stream.owner)
        .collect()
}

/// Jonas and Anna on the canvas, and Marc in their place after that.
fn replaced(sources: &Sources) -> ViewState {
    let mut view = at_home(sources);
    for step in [
        Command::ShowView(View::Party(NIGHT)),
        Command::ShowRoom,
        Command::WatchStream(UserId(JONAS), StreamSource::Screen),
        Command::AddStream(screen_of(ANNA)),
        Command::WatchStream(UserId(MARC), StreamSource::Screen),
    ] {
        turn(&mut view, sources, step);
    }
    assert_eq!(watched(&view), [MARC]);
    view
}

#[test]
fn back_brings_the_streams_that_were_replaced_and_forward_the_one_that_came() {
    let sources = shared_by(&[JONAS, ANNA, MARC]);
    let mut view = replaced(&sources);
    turn(&mut view, &sources, Command::GoBack);
    assert_eq!(watched(&view), [JONAS, ANNA]);
    turn(&mut view, &sources, Command::GoForward);
    assert_eq!(watched(&view), [MARC]);
    turn(&mut view, &sources, Command::GoBack);
    // Adding and leaving change the canvas and are no steps of their own:
    // one more step back is the room.
    turn(&mut view, &sources, Command::AddStream(screen_of(MARC)));
    turn(&mut view, &sources, Command::LeaveStream(screen_of(JONAS)));
    assert_eq!(watched(&view), [ANNA, MARC]);
    let room = go(&mut view, &sources, Command::GoBack);
    assert_eq!(room, Place::Party(NIGHT, PartyPlace::Room(RoomId(LOBBY))));
    assert!(view.watched.is_empty());
    // And the canvas comes back as it was left.
    turn(&mut view, &sources, Command::GoForward);
    assert_eq!(watched(&view), [ANNA, MARC]);
}

#[test]
fn a_stream_that_ended_does_not_come_back_and_a_canvas_without_any_is_passed() {
    let all = shared_by(&[JONAS, ANNA, MARC]);
    let view = replaced(&all);
    // Anna stopped: Jonas is what is left of that canvas.
    let sources = shared_by(&[JONAS, MARC]);
    let mut one_left = view.clone();
    turn(&mut one_left, &sources, Command::GoBack);
    assert_eq!(watched(&one_left), [JONAS]);
    // Both did: the way back leads past it, to the room.
    let sources = shared_by(&[MARC]);
    let mut none_left = view;
    let room = go(&mut none_left, &sources, Command::GoBack);
    assert_eq!(room, Place::Party(NIGHT, PartyPlace::Room(RoomId(LOBBY))));
}

#[test]
fn a_way_back_to_the_canvas_the_user_has_changes_nothing_on_it() {
    let sources = shared_by(&[JONAS, ANNA, MARC]);
    let mut view = replaced(&sources);
    turn(&mut view, &sources, Command::AddStream(screen_of(ANNA)));
    turn(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(screen_of(MARC), true),
    );
    turn(&mut view, &sources, Command::ShowView(View::Settings));
    let before = view.watched.clone();
    turn(&mut view, &sources, Command::GoBack);
    assert_eq!(view.watched, before);

    // One in a window of its own is not brought onto the canvas.
    turn(&mut view, &sources, Command::PopOutStream(screen_of(MARC)));
    turn(&mut view, &sources, Command::ShowView(View::Settings));
    turn(&mut view, &sources, Command::GoBack);
    assert_eq!(watched(&view), [ANNA]);
    assert!(
        view.watched
            .iter()
            .any(|stream| stream.owner == MARC && stream.popped_out)
    );
}

/// Goes back until the window moves no more, a bounded number of times:
/// every canvas on the way.
fn back_to_the_end(view: &mut ViewState, sources: &Sources) -> Vec<Vec<u64>> {
    let mut canvases = Vec::new();
    for _ in 0..12 {
        if let Place::Party(_, PartyPlace::Canvas(_)) = go(view, sources, Command::GoBack) {
            canvases.push(watched(view));
        }
    }
    canvases
}

#[test]
fn a_full_canvas_comes_back_with_the_streams_there_is_room_for_and_back_goes_on() {
    let owners: Vec<u64> = (100..=100 + MAX_WATCHED as u64).collect();
    let (ninth, eight) = owners.split_last().expect("nine");
    let sources = shared_by(&owners);
    let mut view = at_home(&sources);
    turn(&mut view, &sources, Command::ShowView(View::Party(NIGHT)));
    turn(&mut view, &sources, Command::ShowRoom);
    for owner in eight {
        turn(&mut view, &sources, Command::AddStream(screen_of(*owner)));
    }
    assert_eq!(watched(&view), eight);
    let ninth = screen_of(*ninth);
    turn(&mut view, &sources, Command::WatchStream(ninth.0, ninth.1));
    turn(&mut view, &sources, Command::PopOutStream(ninth));

    // The one in its own window is one of the eight.
    let seven = &eight[..MAX_WATCHED - 1];
    let canvases = back_to_the_end(&mut view, &sources);
    assert_eq!(canvases, [seven], "one canvas, once");
    assert_eq!(place(&view, &sources), Place::Home);
    let forward = (0..12).map(|_| {
        go(&mut view, &sources, Command::GoForward);
        watched(&view)
    });
    assert!(forward.collect::<Vec<_>>().contains(&seven.to_vec()));
}

#[test]
fn forward_leads_to_the_stream_that_was_watched_alone_after_the_canvas_with_it() {
    let sources = shared_by(&[JONAS, ANNA]);
    let mut view = at_home(&sources);
    let alone = Command::WatchStream(UserId(JONAS), StreamSource::Screen);
    turn(&mut view, &sources, Command::ShowView(View::Party(NIGHT)));
    turn(&mut view, &sources, Command::ShowRoom);
    turn(&mut view, &sources, alone.clone());
    turn(&mut view, &sources, Command::AddStream(screen_of(ANNA)));
    turn(&mut view, &sources, alone);
    assert_eq!(watched(&view), [JONAS]);
    for _ in 0..2 {
        turn(&mut view, &sources, Command::GoBack);
        assert_eq!(watched(&view), [JONAS, ANNA]);
        turn(&mut view, &sources, Command::GoForward);
        assert_eq!(watched(&view), [JONAS]);
    }
}

#[test]
fn watching_the_stream_that_is_alone_on_the_canvas_again_is_no_new_place() {
    let sources = shared_by(&[JONAS, ANNA]);
    let mut view = at_home(&sources);
    let alone = Command::WatchStream(UserId(JONAS), StreamSource::Screen);
    turn(&mut view, &sources, Command::ShowView(View::Party(NIGHT)));
    turn(&mut view, &sources, Command::ShowRoom);
    turn(&mut view, &sources, alone.clone());
    let canvas = place(&view, &sources);
    turn(&mut view, &sources, alone);
    assert_eq!(place(&view, &sources), canvas, "the same canvas");
    turn(&mut view, &sources, Command::AddStream(screen_of(ANNA)));
    let room = go(&mut view, &sources, Command::GoBack);
    assert_eq!(room, Place::Party(NIGHT, PartyPlace::Room(RoomId(LOBBY))));
}

#[test]
fn back_passes_a_canvas_of_which_only_what_is_on_show_is_left() {
    let room = Place::Party(NIGHT, PartyPlace::Room(RoomId(LOBBY)));
    let watch = |owner| Command::WatchStream(UserId(owner), StreamSource::Screen);
    let add = |owner| Command::AddStream(screen_of(owner));
    let both = shared_by(&[JONAS, ANNA]);
    let after = |steps: &[Command]| {
        let mut view = at_home(&both);
        turn(&mut view, &both, Command::ShowView(View::Party(NIGHT)));
        turn(&mut view, &both, Command::ShowRoom);
        for step in steps {
            turn(&mut view, &both, step.clone());
        }
        view
    };

    // The other one ended.
    let mut view = after(&[watch(JONAS), add(ANNA), watch(JONAS)]);
    let one = shared_by(&[JONAS]);
    assert_eq!(watched(&view), [JONAS]);
    assert_eq!(go(&mut view, &one, Command::GoBack), room);
    // One place forward, and no more.
    let canvas = go(&mut view, &one, Command::GoForward);
    assert_eq!(watched(&view), [JONAS]);
    assert_eq!(go(&mut view, &one, Command::GoForward), canvas);

    // Nothing ended: the other one is in a window of its own.
    let out = Command::PopOutStream(screen_of(ANNA));
    let mut view = after(&[watch(JONAS), add(ANNA), watch(ANNA), add(JONAS), out]);
    assert_eq!(watched(&view), [JONAS]);
    assert_eq!(go(&mut view, &both, Command::GoBack), room);
}
