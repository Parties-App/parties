//! Several streams watched at once: what the commands do to them, and what
//! is asked of the engine for all of them.

use super::super::super::limits::MAX_SHOWN_STREAMS;
use super::super::super::project::project;
use super::*;
use crate::model::MAX_WATCHED;

mod one_at_a_time;

/// Somebody who shares a screen on track 6, and a camera on 9.
const MARC: u64 = 11;
const HIS: StreamName = (UserId(MARC), StreamSource::Screen);
const OWN: StreamName = (UserId(ME), StreamSource::Screen);

/// Jonas and Marc share a screen with sound and a camera each, and the user
/// a screen.
fn two_sharers() -> Sources {
    let live = |mut stream: parties_core::VideoStream| {
        stream.watch = WatchState::Watching;
        stream
    };
    room(
        vec![(VideoKind::Screen, 7)],
        vec![
            live(with_sound(5, JONAS)),
            live(with_sound(6, MARC)),
            live(stream(8, JONAS, VideoKind::Camera)),
            live(stream(9, MARC, VideoKind::Camera)),
        ],
    )
}

/// The window with the screens of both on the canvas.
fn both(sources: &Sources) -> ViewState {
    let mut view = on_party();
    go(&mut view, sources, watch(JONAS));
    go(&mut view, sources, Command::AddStream(HIS));
    view
}

fn names(view: &ViewState) -> Vec<(u64, VideoKind)> {
    view.watched.iter().map(WatchedStream::shared).collect()
}

/// The tracks that are asked for, with whether their pictures are.
fn asked(view: &ViewState, sources: &Sources) -> Vec<(u32, bool)> {
    let wishes = stream_wishes(view, sources).into_iter();
    wishes
        .map(|wish| (wish.stream.track, wish.pictures))
        .collect()
}

fn drawn(view: &ViewState, sources: &Sources) -> Vec<u32> {
    let shown = shown_streams(view, sources).into_iter();
    shown.map(|shown| shown.stream.track).collect()
}

/// The window says which cells are large enough for a camera.
fn draw_cells(view: &mut ViewState, owners: &[u64]) {
    let cells = owners.iter().map(|owner| (*owner, VideoKind::Screen));
    view.watched.take_camera_cells(cells.collect());
}

#[test]
fn a_stream_that_is_added_stands_beside_the_others_and_leaves_alone() {
    let sources = two_sharers();
    let mut view = both(&sources);
    let screens = [(JONAS, VideoKind::Screen), (MARC, VideoKind::Screen)];
    assert_eq!(names(&view), screens);
    assert_eq!(asked(&view, &sources), [(5, true), (6, true)]);
    assert_eq!(drawn(&view, &sources), [5, 6]);

    // One that is there already, one nobody shares, and sound without a
    // picture: nothing changes, and nothing is said.
    let nobodys = (UserId(4242), StreamSource::Screen);
    let music = (UserId(JONAS), StreamSource::Music);
    for name in [SCREEN, HIS, nobodys, music] {
        go(&mut view, &sources, Command::AddStream(name));
        assert_eq!(names(&view), screens);
    }
    // Nor does one leave that is not watched.
    for name in [OWN, nobodys, music] {
        go(&mut view, &sources, Command::LeaveStream(name));
        assert_eq!(names(&view), screens);
    }
    assert!(view.toasts.is_empty());

    // Each leaves by itself, and the rest stay as they were.
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(HIS, true),
    );
    go(&mut view, &sources, Command::LeaveStream(SCREEN));
    assert_eq!(names(&view), [(MARC, VideoKind::Screen)]);
    assert!(first(&view).is_some_and(|marc| marc.diagnostics));
    go(&mut view, &sources, Command::LeaveStream(HIS));
    assert!(view.watched.is_empty());
    // On an empty canvas "Add" is "Watch".
    go(&mut view, &sources, Command::AddStream(HIS));
    assert_eq!(names(&view), [(MARC, VideoKind::Screen)]);
    assert_eq!(view.center, CenterView::Room);
}

#[test]
fn watching_a_stream_takes_the_canvas_and_leaving_it_leaves_all_of_it() {
    let sources = two_sharers();
    let mut view = both(&sources);
    // One of the two: it stays as it is, alone.
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(HIS, true),
    );
    go(&mut view, &sources, watch(MARC));
    assert_eq!(names(&view), [(MARC, VideoKind::Screen)]);
    assert!(first(&view).is_some_and(|marc| marc.diagnostics));
    go(&mut view, &sources, Command::AddStream(SCREEN));
    go(&mut view, &sources, Command::AddStream(OWN));
    go(&mut view, &sources, Command::CloseStream);
    assert!(view.watched.is_empty());
    assert!(stream_wishes(&view, &sources).is_empty());

    // What is in a window of its own stays there through both.
    let mut view = both(&sources);
    go(&mut view, &sources, Command::PopOutStream(HIS));
    go(&mut view, &sources, watch(ME));
    let (own, his) = ((ME, VideoKind::Screen), (MARC, VideoKind::Screen));
    assert_eq!(names(&view), [his, own]);
    // Asked to be watched, it stays in its window.
    go(&mut view, &sources, watch(MARC));
    assert_eq!(names(&view), [his, own]);
    go(&mut view, &sources, Command::CloseStream);
    assert_eq!(names(&view), [his]);
    assert_eq!(asked(&view, &sources), [(6, true)]);
}

#[test]
fn eight_streams_are_watched_and_a_ninth_is_refused_by_the_command() {
    let shared = (0..10).map(|n| stream(20 + n, 100 + u64::from(n), VideoKind::Screen));
    let sources = room(Vec::new(), shared.collect());
    let name = |n: u64| (UserId(100 + n), StreamSource::Screen);
    let mut view = on_party();
    for n in 0..10 {
        go(&mut view, &sources, Command::AddStream(name(n)));
    }
    assert_eq!(view.watched.iter().count(), MAX_WATCHED);
    let first_eight: Vec<_> = (100..108).map(|owner| (owner, VideoKind::Screen)).collect();
    assert_eq!(names(&view), first_eight);
    // Those in windows of their own count.
    go(&mut view, &sources, Command::PopOutStream(name(2)));
    go(&mut view, &sources, Command::AddStream(name(8)));
    assert_eq!(names(&view), first_eight);
    go(&mut view, &sources, Command::ReturnStreams);
    assert_eq!(view.watched.on_canvas().count(), MAX_WATCHED);
    go(&mut view, &sources, Command::PopOutStream(name(2)));
    // "Watch" makes room.
    go(&mut view, &sources, watch(108));
    let two = [(102, VideoKind::Screen), (108, VideoKind::Screen)];
    assert_eq!(names(&view), two);
}

#[test]
fn as_many_streams_are_asked_for_as_eight_screens_with_their_cameras() {
    let pairs = (0..8).flat_map(|n| {
        let owner = 100 + u64::from(n);
        [
            stream(20 + n, owner, VideoKind::Screen),
            stream(40 + n, owner, VideoKind::Camera),
        ]
    });
    let sources = room(Vec::new(), pairs.collect());
    let mut view = on_party();
    for owner in 100..108 {
        let name = (UserId(owner), StreamSource::Screen);
        go(&mut view, &sources, Command::AddStream(name));
    }
    let owners: Vec<u64> = (100..108).collect();
    draw_cells(&mut view, &owners);
    let wishes = stream_wishes(&view, &sources);
    assert_eq!(wishes.len(), MAX_SHOWN_STREAMS);
    // The ones the user opened come first, whatever the bound is.
    assert!(wishes[..8].iter().all(|wish| wish.opened));
    assert!(wishes[8..].iter().all(|wish| !wish.opened && wish.pictures));
}

/// The bound is that of what is watched. Their own camera is seen on every
/// page of a phone, so it is never what a full bound leaves out.
#[test]
fn the_own_camera_of_a_phone_is_drawn_on_top_of_a_full_canvas() {
    let live = |track, owner, kind| parties_core::VideoStream {
        watch: WatchState::Watching,
        ..stream(track, owner, kind)
    };
    let pairs = (0..8).flat_map(|n| {
        let owner = 100 + u64::from(n);
        [
            live(20 + n, owner, VideoKind::Screen),
            live(40 + n, owner, VideoKind::Camera),
        ]
    });
    let sources = room(vec![(VideoKind::Camera, 9)], pairs.collect());
    let mut view = on_party();
    for owner in 100..108 {
        let name = (UserId(owner), StreamSource::Screen);
        go(&mut view, &sources, Command::AddStream(name));
    }
    let owners: Vec<u64> = (100..108).collect();
    draw_cells(&mut view, &owners);
    let at_a_desk = drawn(&view, &sources);
    assert_eq!(at_a_desk.len(), MAX_SHOWN_STREAMS);
    assert!(!at_a_desk.contains(&9));
    view.own_camera.phone = true;
    assert_eq!(drawn(&view, &sources), [at_a_desk, vec![9]].concat());
    // Watched as a stream as well, it is drawn once.
    let own = Command::WatchStream(UserId(ME), StreamSource::Camera);
    go(&mut view, &sources, own);
    assert_eq!(drawn(&view, &sources), [9]);
}

#[test]
fn a_command_about_one_stream_leaves_the_other_as_it_is() {
    let mut sources = two_sharers();
    let mut view = both(&sources);
    let jonas = first(&view);
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(HIS, true),
    );
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(HIS, false),
    );
    let corner = Command::MoveStreamCamera(HIS, Corner::TopLeft);
    go(&mut view, &sources, corner);
    assert_eq!(first(&view), jonas);
    let marc = view.watched.get((MARC, VideoKind::Screen)).copied();
    assert!(marc.is_some_and(|marc| {
        marc.diagnostics && marc.camera_hidden && marc.camera_corner == Corner::TopLeft
    }));

    // How loud, and whether at all, is each one's own.
    let mut effects = go(&mut view, &sources, Command::SetStreamVolume(HIS, 40));
    let volume = Effect::SetStreamVolume {
        session: SESSION,
        user: MARC,
        volume: 0.4,
    };
    assert_eq!(effects, [volume]);
    effects.extend(go(&mut view, &sources, Command::SetStreamMuted(HIS, true)));
    write_through(&mut sources, &effects);
    let watching = project(&sources, &view, NOW).watching;
    let sound = watching
        .streams
        .iter()
        .map(|shown| (shown.volume, shown.muted));
    assert_eq!(sound.collect::<Vec<_>>(), [(100, false), (40, true)]);

    // About a stream that is not watched they change nothing.
    let before = view.clone();
    for command in [
        Command::SetStreamDiagnostics(OWN, true),
        Command::SetStreamCameraShown(OWN, false),
        Command::MoveStreamCamera(OWN, Corner::TopRight),
        Command::SetStreamMuted(OWN, true),
        Command::SetStreamVolume(OWN, 10),
        Command::SetFullscreen(Some(OWN.into())),
        Command::PopOutStream(OWN),
        Command::ReturnStream(OWN),
        Command::LeaveStream(OWN),
    ] {
        assert!(
            go(&mut view, &sources, command.clone()).is_empty(),
            "{command:?}"
        );
        assert_eq!(view, before, "{command:?}");
    }
}

#[test]
fn on_the_whole_screen_only_one_is_received_and_the_others_are_heard() {
    let sources = two_sharers();
    let mut view = both(&sources);
    draw_cells(&mut view, &[JONAS, MARC]);
    let all = [(5, true), (6, true), (8, true), (9, true)];
    assert_eq!(asked(&view, &sources), all);

    go(
        &mut view,
        &sources,
        Command::SetFullscreen(Some(HIS.into())),
    );
    assert!(full_screen(&view, &sources));
    assert_eq!(asked(&view, &sources), [(5, false), (6, true), (9, true)]);
    assert_eq!(drawn(&view, &sources), [6, 9]);
    // Its camera is on it even where its cell had no room for one.
    draw_cells(&mut view, &[JONAS]);
    assert_eq!(asked(&view, &sources), [(5, false), (6, true), (9, true)]);

    // The one in a window of its own is seen beside it.
    go(&mut view, &sources, Command::PopOutStream(SCREEN));
    assert_eq!(asked(&view, &sources), [(5, true), (6, true), (9, true)]);
    go(&mut view, &sources, Command::ReturnStream(SCREEN));
    assert_eq!(asked(&view, &sources), [(5, false), (6, true), (9, true)]);

    // Back in the window all are there again; and when the one on the
    // screen ends, the window comes back with the others.
    let full = view.clone();
    go(&mut view, &sources, Command::SetFullscreen(None));
    draw_cells(&mut view, &[JONAS, MARC]);
    assert_eq!(asked(&view, &sources), all);
    let mut view = full;
    let ended = room(Vec::new(), vec![with_sound(5, JONAS)]);
    stream_upkeep(&mut view, &ended);
    assert_eq!(names(&view), [(JONAS, VideoKind::Screen)]);
    assert!(!full_screen(&view, &ended));
    assert_eq!(asked(&view, &ended), [(5, true)]);
}

#[test]
fn a_stream_that_is_not_on_the_canvas_takes_the_whole_screen_from_no_other() {
    let sources = two_sharers();
    let mut view = both(&sources);
    let camera = (UserId(MARC), StreamSource::Camera);
    go(&mut view, &sources, Command::AddStream(camera));
    go(&mut view, &sources, Command::PopOutStream(HIS));
    go(
        &mut view,
        &sources,
        Command::SetFullscreen(Some(SCREEN.into())),
    );
    let filled = view.watched.full_screen();
    assert_eq!(filled, Some((JONAS, VideoKind::Screen)));

    let nobodys = (UserId(4242), StreamSource::Screen);
    let music = (UserId(MARC), StreamSource::Music);
    let unwatched = (UserId(JONAS), StreamSource::Camera);
    for (which, name) in [
        ("one that ended", nobodys),
        ("sound alone", music),
        ("one nobody watches", unwatched),
        ("one in a window of its own", HIS),
    ] {
        go(
            &mut view,
            &sources,
            Command::SetFullscreen(Some(name.into())),
        );
        assert_eq!(view.watched.full_screen(), filled, "{which}");
    }
    // Another of the canvas does, and none gives it back.
    go(
        &mut view,
        &sources,
        Command::SetFullscreen(Some(camera.into())),
    );
    let filled = view.watched.full_screen();
    assert_eq!(filled, Some((MARC, VideoKind::Camera)));
    go(&mut view, &sources, Command::SetFullscreen(None));
    assert_eq!(view.watched.full_screen(), None);
}

#[test]
fn a_camera_is_received_once_and_only_where_there_is_room_for_it() {
    let sources = two_sharers();
    let mut view = both(&sources);
    // The window did not say yet that a cell has room for one.
    assert_eq!(asked(&view, &sources), [(5, true), (6, true)]);
    draw_cells(&mut view, &[MARC]);
    assert_eq!(asked(&view, &sources), [(5, true), (6, true), (9, true)]);
    // Watched itself it is not a small picture as well.
    let camera = (UserId(MARC), StreamSource::Camera);
    go(&mut view, &sources, Command::AddStream(camera));
    draw_cells(&mut view, &[JONAS, MARC]);
    let watched = [(5, true), (6, true), (9, true), (8, true)];
    assert_eq!(asked(&view, &sources), watched);
    let watching = project(&sources, &view, NOW).watching;
    let insets = watching.streams.iter().map(|shown| shown.camera.is_some());
    assert_eq!(insets.collect::<Vec<_>>(), [true, false, false]);
    go(&mut view, &sources, Command::LeaveStream(camera));
    assert_eq!(
        asked(&view, &sources),
        [(5, true), (6, true), (8, true), (9, true)]
    );
}

#[test]
fn streams_go_to_windows_of_their_own_beside_each_other_and_keep_their_places() {
    let sources = two_sharers();
    let mut view = both(&sources);
    go(&mut view, &sources, Command::AddStream(OWN));
    let order = names(&view);
    let apart = |view: &ViewState| -> Vec<u64> {
        let apart = view.watched.iter().filter(|stream| stream.popped_out);
        apart.map(|stream| stream.owner).collect()
    };
    go(&mut view, &sources, Command::PopOutStream(SCREEN));
    assert_eq!(apart(&view), [JONAS]);
    // Another one goes out: the first stays in its window.
    go(&mut view, &sources, Command::PopOutStream(HIS));
    assert_eq!(apart(&view), [JONAS, MARC]);
    assert_eq!(names(&view), order);

    // Both are seen in their windows while the main one shows a chat.
    go(&mut view, &sources, Command::ShowChat);
    assert_eq!(asked(&view, &sources), [(5, true), (6, true)]);
    // And while it is in the tray.
    let mut in_tray = view.clone();
    in_tray.shown = false;
    stream_upkeep(&mut in_tray, &sources);
    assert_eq!(apart(&in_tray), [JONAS, MARC]);
    assert_eq!(asked(&in_tray, &sources), [(5, true), (6, true)]);
    // One that comes back is heard only, and the other goes on.
    go(&mut view, &sources, Command::ReturnStream(SCREEN));
    assert_eq!(apart(&view), [MARC]);
    assert_eq!(asked(&view, &sources), [(5, false), (6, true)]);
    go(&mut view, &sources, Command::PopOutStream(SCREEN));

    // One that is closed leaves alone, and so does one that ends.
    let mut closed = view.clone();
    go(&mut closed, &sources, Command::LeaveStream(HIS));
    assert_eq!(apart(&closed), [JONAS]);
    assert_eq!(asked(&closed, &sources), [(5, true)]);
    let left = room(vec![(VideoKind::Screen, 7)], vec![with_sound(6, MARC)]);
    stream_upkeep(&mut view, &left);
    assert_eq!(apart(&view), [MARC]);
    assert_eq!(asked(&view, &left), [(6, true)]);
}

#[test]
fn what_ends_one_stream_ends_that_one_and_what_ends_the_room_ends_all() {
    let sources = two_sharers();
    let three = |out: &[StreamName]| {
        let mut view = both(&sources);
        go(&mut view, &sources, Command::AddStream(OWN));
        for name in out {
            go(&mut view, &sources, Command::PopOutStream(*name));
        }
        view
    };
    // Jonas stops sharing.
    let mut view = three(&[]);
    let left = room(vec![(VideoKind::Screen, 7)], vec![with_sound(6, MARC)]);
    stream_upkeep(&mut view, &left);
    let rest = [(MARC, VideoKind::Screen), (ME, VideoKind::Screen)];
    assert_eq!(names(&view), rest);
    // One that is refused leaves alone too, and that is said.
    let refused = Outcome::WatchRefused {
        stream: SCREEN_OF_JONAS,
        error: VideoError::TooManyWatched,
    };
    let mut view = three(&[]);
    settle(&mut view, &sources, refused, NOW);
    assert_eq!(names(&view), rest);
    assert_eq!(view.toasts.len(), 1);

    // The connection, the room: all of them, those in windows too.
    for out in [&[][..], &[HIS], &[HIS, SCREEN]] {
        let mut lost = sources.clone();
        data(&mut lost).connection = ConnectionState::Reconnecting {
            attempt: 1,
            retry_in: core::time::Duration::from_secs(1),
        };
        let mut view = three(out);
        stream_upkeep(&mut view, &lost);
        assert!(view.watched.is_empty());
        // The connection is back: nothing is watched by itself.
        stream_upkeep(&mut view, &sources);
        assert!(stream_wishes(&view, &sources).is_empty());

        let mut view = three(out);
        go(&mut view, &sources, Command::LeaveRoom);
        assert!(view.watched.is_empty());
    }
    // Another party in front leaves the canvas, and the windows stay.
    let mut view = three(&[HIS, SCREEN]);
    view.leave_party_view();
    let apart = [(JONAS, VideoKind::Screen), (MARC, VideoKind::Screen)];
    assert_eq!(names(&view), apart);
}

#[test]
fn every_stream_has_a_card_of_its_own() {
    let sources = two_sharers();
    let mut view = both(&sources);
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(SCREEN, true),
    );
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(HIS, true),
    );
    assert!(diagnostics_in_view(&view, &sources).streams);
    let cards = |view: &ViewState| -> Vec<StreamName> {
        let shown = project(&sources, view, NOW).diagnostics.streams;
        shown.into_iter().map(|card| card.stream).collect()
    };
    assert_eq!(cards(&view), [SCREEN, HIS]);
    // Under the one that has the whole screen nobody reads another's.
    go(
        &mut view,
        &sources,
        Command::SetFullscreen(Some(HIS.into())),
    );
    assert_eq!(cards(&view), [HIS]);
    go(
        &mut view,
        &sources,
        Command::SetStreamDiagnostics(HIS, false),
    );
    assert!(!diagnostics_in_view(&view, &sources).any());
    go(&mut view, &sources, Command::SetFullscreen(None));
    assert_eq!(cards(&view), [SCREEN]);
}
