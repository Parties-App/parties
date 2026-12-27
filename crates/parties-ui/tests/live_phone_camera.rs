//! The camera of a phone behind the window, end to end: the user's own picture
//! before it is sent, the stream it goes on into, the turn to the other side,
//! and what becomes of it when the window is not shown any more. With it the
//! notices, which wait for the window. And that the camera is free before a photo
//! of the user is asked for.
//!
//! Nothing here opens a camera. The two of the phone are test patterns that
//! count how often they are opened: one at the front, and one at the back whose
//! picture stands upright.

#![cfg(feature = "live")]

mod live_support;

use core::time::Duration;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use live_support::real::RealServer;
use live_support::video::{claim, stream_of};
use live_support::{Live, POLL, Setup, soon};
use parties_core::video::{CameraSide, CameraTarget, OpenedSource, SourceError, VideoSources};
use parties_core::{ShareSource, ShareTargets, VideoHost};
use parties_encdec::{Codec, CodecSet};
use parties_ui::Command;
use parties_ui::live::limits::{CAMERA_RELEASE_WAIT, TOAST_LIFETIME};
use parties_ui::live::{ChooseFiles, FileRequest, LiveOptions};
use parties_ui::model::{self, OwnPicture, StreamSource};
use parties_video::source::synthetic::SyntheticSource;
use parties_video::{CapturedFrame, Codecs, SourceKind, SourceRequest, VideoSource};

const FRONT: (u32, u32) = (320, 180);
const BACK: (u32, u32) = (180, 320);

#[derive(Default)]
struct Cameras {
    /// The names of those that were opened, in order.
    opened: Mutex<Vec<String>>,
    open_now: AtomicUsize,
    /// How long the system takes to stop one, in milliseconds.
    takes_to_stop: AtomicU64,
}

impl Cameras {
    fn opened(&self) -> Vec<String> {
        self.opened.lock().expect("the names").clone()
    }
}

struct TwoCameras(Arc<Cameras>);

impl VideoSources for TwoCameras {
    fn targets(&self) -> ShareTargets {
        let camera = |id: &str, side| CameraTarget {
            side: Some(side),
            ..CameraTarget::new(id.to_owned(), format!("{id} camera"))
        };
        ShareTargets {
            cameras: vec![
                camera("front", CameraSide::Front),
                camera("back", CameraSide::Back),
            ],
            ..ShareTargets::default()
        }
    }

    fn open(&self, source: &ShareSource) -> Result<OpenedSource, SourceError> {
        let ShareSource::Camera { id } = source else {
            return Err(SourceError::Unavailable("a phone shares its cameras alone"));
        };
        let (width, height) = if id == "back" { BACK } else { FRONT };
        self.0.opened.lock().expect("the names").push(id.clone());
        self.0.open_now.fetch_add(1, Ordering::AcqRel);
        Ok(OpenedSource {
            source: Box::new(OpenCamera {
                pattern: SyntheticSource::new(width, height, 30),
                cameras: Arc::clone(&self.0),
            }),
            device: None,
            scaler: None,
            preview: None,
        })
    }
}

struct OpenCamera {
    pattern: SyntheticSource,
    cameras: Arc<Cameras>,
}

impl VideoSource for OpenCamera {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        self.pattern.start(request)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        self.pattern.next_frame(timeout)
    }

    fn stop(&mut self) {
        self.pattern.stop();
    }
}

impl Drop for OpenCamera {
    fn drop(&mut self) {
        let takes = self.cameras.takes_to_stop.load(Ordering::Acquire);
        std::thread::sleep(Duration::from_millis(takes));
        self.cameras.open_now.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A phone in the voice room of a new server, of which its user is the owner.
async fn in_a_room(seed: u8) -> (RealServer, Live, Arc<Cameras>) {
    let cameras = Arc::new(Cameras::default());
    let (server, live) = in_a_room_with(seed, &cameras, None).await;
    (server, live, cameras)
}

/// The same with a shell that takes `photos`.
async fn in_a_room_with(
    seed: u8,
    cameras: &Arc<Cameras>,
    photos: Option<ChooseFiles>,
) -> (RealServer, Live) {
    let host = VideoHost::new(
        Codecs::software(),
        CodecSet::of(Codec::Av1).with(Codec::H264),
        TwoCameras(Arc::clone(cameras)),
    );
    let live = Live::with(Setup {
        identity: Some(seed),
        video: Some(host),
        options: LiveOptions {
            phone_camera: true,
            sends_camera: true,
            takes_photos: photos.is_some(),
            files: photos,
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    let server = RealServer::start(seed);
    claim(&live, &server).await;
    let state = live
        .until("a voice room", |state| !state.voice_rooms.is_empty())
        .await;
    live.dispatch(Command::JoinRoom(state.voice_rooms[0].id));
    live.until("the room", |state| state.me.room.is_some())
        .await;
    (server, live)
}

/// The user sees themselves, and sends that picture into the room.
async fn turns_the_camera_on(live: &Live) {
    live.dispatch(Command::ToggleStream(StreamSource::Camera));
    live.until("their own picture", |state| {
        state.me.own_camera.picture == OwnPicture::Running
    })
    .await;
    live.dispatch(Command::StartCamera);
    live.until("the camera, on", |state| {
        stream_of(state, state.me.user, StreamSource::Camera).is_some()
    })
    .await;
}

async fn eventually(what: &str, wanted: impl Fn() -> bool) {
    soon(async {
        while !wanted() {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
    assert!(wanted(), "{what}");
}

/// The size of the picture the user sees of themselves before it is sent.
fn picture(live: &Live) -> Option<(u32, u32)> {
    let picture = live.model.camera_preview_picture()?;
    Some((picture.width(), picture.height()))
}

/// The size of the picture of the camera that is on.
fn sent(live: &Live) -> Option<(u32, u32)> {
    let surfaces = live.model.stream_surfaces();
    let own = surfaces
        .iter()
        .find(|surface| surface.source == StreamSource::Camera)?;
    Some((own.image.width(), own.image.height()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_camera_that_is_seen_is_the_one_that_is_sent() {
    let (server, live, cameras) = in_a_room(161).await;
    live.dispatch(Command::ToggleStream(StreamSource::Camera));
    live.until("their own picture", |state| {
        state.me.own_camera.picture == OwnPicture::Running
    })
    .await;
    eventually("the picture of the front", || picture(&live) == Some(FRONT)).await;
    let own = live.state().me.own_camera;
    assert!(own.is_mirrored() && !live.state().me.streams.camera);

    // The back, and the front again.
    for (size, side) in [
        (BACK, model::CameraSide::Back),
        (FRONT, model::CameraSide::Front),
    ] {
        let other = live.state().me.own_camera.other;
        live.dispatch(Command::SelectCamera(other.expect("the other side")));
        assert!(live.state().me.own_camera.turning);
        assert!(picture(&live).is_some(), "the last picture stays");
        live.until("the other side", |state| {
            state.me.own_camera.side == Some(side) && !state.me.own_camera.turning
        })
        .await;
        eventually("its picture", || picture(&live) == Some(size)).await;
    }
    assert_eq!(cameras.opened(), ["front", "back", "front"]);

    // The camera that runs goes on into the stream: none is opened for it.
    live.dispatch(Command::StartCamera);
    let state = live
        .until("the camera, on", |state| {
            state.me.streams.camera
                && stream_of(state, state.me.user, StreamSource::Camera).is_some()
        })
        .await;
    assert!(state.camera_menu.is_none());
    assert_eq!(state.me.own_camera.picture, OwnPicture::Off);
    eventually("their own stream", || sent(&live) == Some(FRONT)).await;
    assert_eq!(cameras.opened().len(), 3);

    // It turns in the stream, which nobody has to open anew.
    let track = |live: &Live| {
        let session = live.reader.engine().sessions[0].id;
        let state = live
            .reader
            .session(session)
            .expect("the session")
            .snapshot();
        let share = state.shares.values().next().expect("the camera is on");
        share.track_id
    };
    let before = track(&live);
    live.dispatch(Command::TurnCamera);
    live.until("the back, on", |state| {
        let own = state.me.own_camera;
        own.side == Some(model::CameraSide::Back) && !own.turning
    })
    .await;
    eventually("the picture of the back", || sent(&live) == Some(BACK)).await;
    assert!(before.is_some() && track(&live) == before);
    assert_eq!(cameras.opened().len(), 4);

    live.core.stop().await;
    eventually("the camera is let go of", || {
        cameras.open_now.load(Ordering::Acquire) == 0
    })
    .await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_camera_goes_off_with_the_window_and_the_voice_goes_on() {
    let (server, live, cameras) = in_a_room(162).await;
    let released = || cameras.open_now.load(Ordering::Acquire) == 0;
    let sees_themselves = async || {
        live.dispatch(Command::ToggleStream(StreamSource::Camera));
        live.until("their own picture", |state| {
            state.me.own_camera.picture == OwnPicture::Running
        })
        .await;
    };

    // Before it is sent: the menu is gone with its camera.
    sees_themselves().await;
    live.core.set_shown(false);
    eventually("the camera is let go of", released).await;
    live.core.set_shown(true);
    live.until("no menu", |state| state.camera_menu.is_none())
        .await;

    // While it is sent.
    sees_themselves().await;
    live.dispatch(Command::StartCamera);
    live.until("the camera, on", |state| {
        stream_of(state, state.me.user, StreamSource::Camera).is_some()
    })
    .await;
    live.core.set_shown(false);
    eventually("the camera is off", released).await;
    let state = live
        .until("no camera", |state| !state.me.streams.camera)
        .await;
    assert!(state.me.room.is_some(), "the voice goes on");
    let told = |state: &parties_ui::model::ShellState| {
        let toasts = state.toasts.iter();
        toasts
            .filter(|toast| toast.text == "Your camera was turned off.")
            .count()
    };
    assert_eq!(told(&state), 0);
    live.core.set_shown(true);
    live.until("a word of it", |state| told(state) == 1).await;
    // It does not come back by itself.
    live.settled().await;
    assert!(released() && !live.state().me.streams.camera);

    live.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_notice_waits_until_the_window_of_a_phone_is_shown_again() {
    let live = Live::with(Setup {
        identity: Some(163),
        options: LiveOptions {
            phone_camera: true,
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    let is_there = || live.state().toasts.iter().any(|it| it.text == "Saved.");
    live.core.notice(false, "Saved.");
    live.core.set_shown(false);
    // Longer than it stays before somebody who looks.
    tokio::time::sleep(TOAST_LIFETIME + Duration::from_secs(1)).await;
    assert!(is_there(), "nobody has read it");
    live.core.set_shown(true);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(is_there(), "the user is back a moment ago");
    eventually("it leaves by itself", || !is_there()).await;
    live.core.stop().await;
}

/// A shell that writes down how many cameras of the client are open when it is
/// asked for a photo. The user takes none.
fn photos(cameras: &Arc<Cameras>) -> (ChooseFiles, Arc<Mutex<Vec<usize>>>) {
    let open = Arc::new(Mutex::new(Vec::new()));
    let (cameras, written) = (Arc::clone(cameras), Arc::clone(&open));
    let ask: ChooseFiles = Arc::new(move |request: &FileRequest, _: &dyn Fn()| {
        assert_eq!(*request, FileRequest::Photo);
        let open_now = cameras.open_now.load(Ordering::Acquire);
        written.lock().expect("the numbers").push(open_now);
        Ok(Vec::new())
    });
    (ask, open)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_photo_is_asked_for_once_the_camera_of_the_room_is_released() {
    let cameras = Arc::new(Cameras::default());
    let (ask, open) = photos(&cameras);
    let (server, live) = in_a_room_with(164, &cameras, Some(ask)).await;
    turns_the_camera_on(&live).await;
    // Much longer than the way of the command through the client.
    cameras.takes_to_stop.store(800, Ordering::Release);

    live.dispatch(Command::TakePicture);
    let asked = || open.lock().expect("the numbers").clone();
    eventually("the shell is asked", || !asked().is_empty()).await;
    assert_eq!(asked(), [0]);
    let state = live
        .until("a word of it", |state| !state.toasts.is_empty())
        .await;
    assert_eq!(state.toasts.len(), 1);
    assert_eq!(state.toasts[0].text, "Your camera was turned off.");
    assert!(state.me.room.is_some(), "the voice goes on");
    // It does not come back by itself.
    live.settled().await;
    assert!(!live.state().me.streams.camera);
    assert_eq!(cameras.opened().len(), 1);

    live.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_that_is_not_released_holds_the_photo_up_for_a_moment_only() {
    let cameras = Arc::new(Cameras::default());
    let (ask, open) = photos(&cameras);
    let (server, live) = in_a_room_with(165, &cameras, Some(ask)).await;
    turns_the_camera_on(&live).await;
    let stuck = CAMERA_RELEASE_WAIT + Duration::from_secs(3);
    let stuck = u64::try_from(stuck.as_millis()).expect("it is short");
    cameras.takes_to_stop.store(stuck, Ordering::Release);

    let pressed = Instant::now();
    live.dispatch(Command::TakePicture);
    let asked = || open.lock().expect("the numbers").clone();
    eventually("the shell is asked", || !asked().is_empty()).await;
    assert_eq!(asked(), [1], "it is still open");
    assert!(pressed.elapsed() >= CAMERA_RELEASE_WAIT);

    live.core.stop().await;
    server.shutdown().await;
}
