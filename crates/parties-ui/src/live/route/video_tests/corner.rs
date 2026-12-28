//! The camera of who shares a watched screen, in a corner of it.

use super::*;
use crate::model::CameraInset;

/// Jonas shares a screen with its sound (track 5) and has a camera on
/// (track 8); somebody else has a camera on alone (track 9).
pub(super) fn screen_and_camera() -> Sources {
    let mut screen = with_sound(5, JONAS);
    screen.watch = WatchState::Watching;
    let mut camera = stream(8, JONAS, VideoKind::Camera);
    camera.watch = WatchState::Subscribing;
    room(
        Vec::new(),
        vec![screen, camera, stream(9, 11, VideoKind::Camera)],
    )
}

pub(super) const CAMERA_OF_JONAS: StreamKey = StreamKey {
    session: SESSION,
    track: 8,
};

/// The camera in the corner of the stream on show, as the window shows it.
pub(super) fn inset(sources: &Sources, view: &ViewState) -> Option<CameraInset> {
    stream_shown(sources, view)?.camera
}

#[test]
fn the_screen_of_a_member_with_a_camera_shows_the_camera_in_a_corner() {
    use crate::model::CameraInset;
    let sources = screen_and_camera();
    let mut view = on_party();
    assert_eq!(camera_wish(&view, &sources), None, "nothing is on show");

    go(&mut view, &sources, watch(JONAS));
    assert_eq!(
        inset(&sources, &view),
        Some(CameraInset {
            hidden: false,
            corner: Corner::BottomRight,
        })
    );
    // The window watches the pair: the screen as the stream on show, and
    // the camera next to it.
    assert_eq!(
        stream_wish(&view, &sources).map(|wish| wish.stream),
        Some(SCREEN_OF_JONAS)
    );
    assert_eq!(camera_wish(&view, &sources), Some(CAMERA_OF_JONAS));
    // Both are drawn: the screen, and the camera on it.
    let drawn: Vec<_> = shown_streams(&view, &sources)
        .into_iter()
        .map(|shown| (shown.stream.track, shown.owner, shown.kind, shown.own))
        .collect();
    assert_eq!(
        drawn,
        [
            (5, JONAS, VideoKind::Screen, false),
            (8, JONAS, VideoKind::Camera, false),
        ]
    );

    // Only that pair. The camera opened as the stream on show has no
    // second picture, and is watched as the one stream.
    go(
        &mut view,
        &sources,
        Command::WatchStream(UserId(JONAS), StreamSource::Camera),
    );
    assert_eq!(inset(&sources, &view), None);
    assert_eq!(camera_wish(&view, &sources), None);
    assert_eq!(
        stream_wish(&view, &sources).map(|wish| wish.stream),
        Some(CAMERA_OF_JONAS)
    );
    // Somebody who has a camera and no screen has no such pair, and
    // neither has the screen of somebody without a camera.
    go(
        &mut view,
        &sources,
        Command::WatchStream(UserId(11), StreamSource::Camera),
    );
    assert_eq!(inset(&sources, &view), None);
    assert_eq!(camera_wish(&view, &sources), None);
    let alone = room(Vec::new(), vec![with_sound(5, JONAS)]);
    let mut view = on_party();
    go(&mut view, &alone, watch(JONAS));
    assert_eq!(inset(&alone, &view), None);
    assert_eq!(camera_wish(&view, &alone), None);
    assert_eq!(shown_streams(&view, &alone).len(), 0, "not asked for yet");
}

#[test]
fn the_camera_is_watched_only_while_its_small_picture_is_drawn() {
    let sources = screen_and_camera();
    let mut view = on_party();
    go(&mut view, &sources, watch(JONAS));
    let watched = Some(CAMERA_OF_JONAS);
    assert_eq!(camera_wish(&view, &sources), watched);
    let tracks = |view: &ViewState| -> Vec<u32> {
        shown_streams(view, &sources)
            .into_iter()
            .map(|shown| shown.stream.track)
            .collect()
    };
    assert_eq!(tracks(&view), [5, 8]);

    // The user puts the picture away: the camera is given back, and the
    // screen goes on. The button brings both back.
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(SCREEN, false),
    );
    assert_eq!(camera_wish(&view, &sources), None);
    assert_eq!(tracks(&view), [5]);
    assert_eq!(
        inset(&sources, &view).map(|inset| inset.hidden),
        Some(true),
        "the button of the bar stays, to bring it back"
    );
    assert!(stream_wish(&view, &sources).is_some_and(|wish| wish.pictures));
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(SCREEN, true),
    );
    assert_eq!(camera_wish(&view, &sources), watched);
    assert_eq!(tracks(&view), [5, 8]);

    // The room leaves the middle of the window: the screen stays watched
    // for its sound, without its pictures; the camera, which has no sound,
    // is given back whole.
    go(&mut view, &sources, Command::ShowChat);
    assert_eq!(camera_wish(&view, &sources), None);
    assert_eq!(
        stream_wish(&view, &sources),
        Some(StreamWish {
            stream: SCREEN_OF_JONAS,
            pictures: false,
            opened: true,
        })
    );
    assert!(tracks(&view).is_empty());
    go(&mut view, &sources, Command::ShowRoom);
    assert_eq!(camera_wish(&view, &sources), watched);
    // The window is in the tray, or minimised.
    view.shown = false;
    assert_eq!(camera_wish(&view, &sources), None);
    view.shown = true;
    // Settings, Home, the settings of the party.
    for hide in [
        (|view: &mut ViewState| view.view = View::Settings) as fn(&mut ViewState),
        |view| view.view = View::Home,
        |view| view.party_settings = Some(PartySettingsPage::Overview),
    ] {
        let mut elsewhere = view.clone();
        hide(&mut elsewhere);
        assert_eq!(camera_wish(&elsewhere, &sources), None);
        assert!(shown_streams(&elsewhere, &sources).is_empty());
    }
    assert_eq!(camera_wish(&view, &sources), watched);

    // On the whole screen the picture is on the stream as in the window.
    go(
        &mut view,
        &sources,
        Command::SetStreamFullscreen(Some(SCREEN)),
    );
    assert_eq!(camera_wish(&view, &sources), watched);
    go(&mut view, &sources, Command::SetStreamFullscreen(None));

    // A session that lost its connection watches nothing.
    let mut lost = sources.clone();
    data(&mut lost).connection = ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: core::time::Duration::from_secs(1),
    };
    assert_eq!(camera_wish(&view, &lost), None);
}

#[test]
fn the_small_picture_leaves_when_the_camera_ends_and_the_screen_stays() {
    let sources = screen_and_camera();
    let mut view = on_party();
    go(&mut view, &sources, watch(JONAS));
    assert!(inset(&sources, &view).is_some());

    // Jonas turns his camera off: the screen is still what is watched.
    let ended = room(Vec::new(), vec![with_sound(5, JONAS)]);
    stream_upkeep(&mut view, &ended);
    assert_eq!(
        first(&view).map(|shown| (shown.owner, shown.kind)),
        Some((JONAS, VideoKind::Screen))
    );
    assert_eq!(inset(&ended, &view), None);
    assert_eq!(camera_wish(&view, &ended), None);
    assert_eq!(
        stream_wish(&view, &ended).map(|wish| wish.stream),
        Some(SCREEN_OF_JONAS)
    );
    // It comes back on with the camera, as the user left it.
    stream_upkeep(&mut view, &sources);
    assert_eq!(camera_wish(&view, &sources), Some(CAMERA_OF_JONAS));

    // The screen ends and the camera stays: the stream on show is gone,
    // and nothing is watched in its place.
    let camera_only = room(Vec::new(), vec![stream(8, JONAS, VideoKind::Camera)]);
    stream_upkeep(&mut view, &camera_only);
    assert_eq!(first(&view), None);
    assert_eq!(camera_wish(&view, &camera_only), None);
}

#[test]
fn the_corner_of_the_small_picture_is_remembered_while_the_client_runs() {
    let sources = screen_and_camera();
    let mut view = on_party();
    go(&mut view, &sources, watch(JONAS));
    // Where a drag let the picture go: nothing is asked of the engine.
    assert!(
        go(
            &mut view,
            &sources,
            Command::MoveStreamCamera(SCREEN, Corner::TopLeft)
        )
        .is_empty()
    );
    assert_eq!(
        inset(&sources, &view).map(|inset| inset.corner),
        Some(Corner::TopLeft)
    );
    // Hidden and back: where it was.
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(SCREEN, false),
    );
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(SCREEN, true),
    );
    assert_eq!(
        inset(&sources, &view).map(|inset| inset.corner),
        Some(Corner::TopLeft)
    );
    // The stream is closed and opened again, and the room is left and
    // another party comes in front: the corner is the window's, not the
    // stream's.
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown(SCREEN, false),
    );
    go(&mut view, &sources, Command::CloseStream);
    assert_eq!(first(&view), None);
    go(&mut view, &sources, watch(JONAS));
    assert_eq!(
        inset(&sources, &view),
        Some(crate::model::CameraInset {
            // A stream that comes on show has its camera on show.
            hidden: false,
            corner: Corner::TopLeft,
        })
    );
    view.leave_party_view();
    go(&mut view, &sources, watch(JONAS));
    let corner = inset(&sources, &view).map(|inset| inset.corner);
    assert_eq!(corner, Some(Corner::TopLeft));
}

#[test]
fn the_users_own_screen_shows_their_own_camera_as_it_was_captured() {
    let sources = room(
        vec![(VideoKind::Screen, 7), (VideoKind::Camera, 6)],
        Vec::new(),
    );
    let mut view = on_party();
    go(&mut view, &sources, watch(ME));
    assert!(inset(&sources, &view).is_some());
    // Nothing is watched for it: neither stream is asked of the party.
    assert_eq!(stream_wish(&view, &sources), None);
    assert_eq!(camera_wish(&view, &sources), None);
    // Both previews are drawn.
    let drawn: Vec<_> = shown_streams(&view, &sources)
        .into_iter()
        .map(|shown| (shown.stream.track, shown.kind, shown.own))
        .collect();
    assert_eq!(
        drawn,
        [(7, VideoKind::Screen, true), (6, VideoKind::Camera, true)]
    );
    // Put away, only the screen is.
    go(
        &mut view,
        &sources,
        Command::SetStreamCameraShown((UserId(ME), StreamSource::Screen), false),
    );
    assert_eq!(shown_streams(&view, &sources).len(), 1);
}

// --- A stream in a window of its own ---
