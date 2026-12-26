//! The canvas as a place: what changes it, and what a way back makes of
//! streams that ended meanwhile.

use super::*;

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
