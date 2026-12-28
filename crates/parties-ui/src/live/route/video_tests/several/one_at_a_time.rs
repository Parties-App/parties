//! A phone, which shows one stream at a time: what its pages ask for, in any
//! order, never has a second one received, nor any behind another page.

use super::*;
use crate::model::CenterView;

const CAMERA: StreamName = (UserId(JONAS), StreamSource::Camera);

/// The track of a stream, and that of the camera of its owner beside it.
fn tracks(name: StreamName) -> (u32, Option<u32>) {
    match name {
        SCREEN => (5, Some(8)),
        HIS => (6, Some(9)),
        CAMERA => (8, None),
        other => panic!("{other:?} was not asked for"),
    }
}

/// What the pages of a phone send about streams and places. A phone has no
/// use for the last two, which would find nothing else either.
fn asked_for(shown: Option<StreamName>) -> Vec<Command> {
    let watch = |(owner, source)| Command::WatchStream(owner, source);
    let mut commands: Vec<Command> = [SCREEN, HIS, CAMERA].map(watch).to_vec();
    if let Some(shown) = shown {
        commands.extend([
            Command::SetStreamFullscreen(Some(shown)),
            Command::SetStreamCameraShown(shown, false),
            Command::CloseStream,
        ]);
    }
    commands.extend([
        Command::SetStreamFullscreen(None),
        Command::ShowLists,
        Command::ShowRoom,
        Command::GoBack,
        Command::GoForward,
    ]);
    commands
}

/// What is received is the stream of the phone, with the camera in its
/// corner, and pictures only for the page of the room.
fn is_true(view: &ViewState, sources: &Sources, way: &[String]) -> Option<StreamName> {
    let state = project(sources, view, NOW);
    let names: Vec<StreamName> = state
        .watching
        .streams
        .iter()
        .map(StreamView::name)
        .collect();
    assert!(names.len() <= 1, "{way:?}: {names:?}");
    let shown = names.first().copied();
    let in_room = state.center == CenterView::Room;
    let stage = state.watching.streams.first();
    let has_corner =
        in_room && stage.is_some_and(|stream| stream.camera.is_some_and(|inset| !inset.hidden));
    let (track, camera) = shown.map(tracks).unzip();
    let expected: Vec<(u32, bool)> = track
        .map(|track| (track, in_room))
        .into_iter()
        .chain(camera.flatten().filter(|_| has_corner).map(|it| (it, true)))
        .collect();
    assert_eq!(asked(view, sources), expected, "{way:?}");
    shown
}

fn walk(view: &ViewState, sources: &Sources, way: &mut Vec<String>, steps: u32, seen: &mut usize) {
    let shown = is_true(view, sources, way);
    *seen += usize::from(shown.is_some());
    if steps == 0 {
        return;
    }
    for command in asked_for(shown) {
        way.push(format!("{command:?}"));
        let mut next = view.clone();
        route(&mut next, sources, command, NOW);
        stream_upkeep(&mut next, sources);
        let state = project(sources, &next, NOW);
        note_place(&mut next, sources, &state);
        walk(&next, sources, way, steps - 1, seen);
        way.pop();
    }
}

#[test]
fn a_phone_receives_the_stream_it_shows_and_no_other() {
    let sources = two_sharers();
    let mut view = on_party();
    route(&mut view, &sources, Command::ShowLists, NOW);
    let mut seen = 0;
    walk(&view, &sources, &mut Vec::new(), 4, &mut seen);
    assert!(seen > 1000, "a stream was on show only {seen} times");
}
