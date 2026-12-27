//! Another camera while one is shared, against a server that follows a
//! script. The cameras are test patterns: one at the front, one at the
//! back whose picture is upright, and two that do not work.

mod support;

use core::time::Duration;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use parties_core::video::{Codec, OpenedSource, SourceError, SyntheticSources};
use parties_core::{
    Camera, CameraFormat, CameraPreviewState, Change, ChangeStream, ConnectionState, SessionHandle,
    SessionId, SessionReader, SessionState, ShareEnd, ShareKind, SharePhase, ShareSettings,
    ShareSource, ShareTargets, Update, VideoControl, VideoError, VideoHost, VideoSources,
};
use parties_encdec::CodecSet;
use parties_perm::LimitKind;
use parties_proto::ids::TrackId;
use parties_proto::media::{KeyframeReason, KeyframeRequest};
use parties_proto::v2::StatusCode;
use parties_video::source::synthetic::SyntheticSource;
use parties_video::{CapturedFrame, Codecs, SourceKind, SourceRequest, VideoSource};
use support::room::{FIRST_USER, RoomServer};
use support::{Client, LOBBY, soon, wait_for};

/// What became of the cameras.
#[derive(Default)]
struct Cameras {
    /// The names of those that were opened, in order.
    opened: Mutex<Vec<String>>,
    open_now: AtomicUsize,
    most_open: AtomicUsize,
    stopped: AtomicUsize,
    /// The one at the front does not open any more.
    front_is_gone: AtomicBool,
}

impl Cameras {
    fn opened(&self) -> Vec<String> {
        self.opened.lock().expect("the names").clone()
    }
}

struct PhoneCameras(Arc<Cameras>);

fn named(name: &str) -> ShareSource {
    ShareSource::Camera {
        id: name.to_owned(),
    }
}

impl VideoSources for PhoneCameras {
    fn targets(&self) -> ShareTargets {
        ShareTargets::default()
    }

    fn open(&self, source: &ShareSource) -> Result<OpenedSource, SourceError> {
        let ShareSource::Camera { id } = source else {
            return SyntheticSources::open_pattern(source);
        };
        let (width, height) = match id.as_str() {
            "back" => (360, 640),
            "front" if self.0.front_is_gone.load(Ordering::Acquire) => {
                return Err(SourceError::Closed(SourceKind::Camera));
            }
            "held" => return Err(SourceError::InUse(SourceKind::Camera)),
            // "beside" has the size of the one at the front.
            _ => (640, 360),
        };
        self.0.opened.lock().expect("the names").push(id.clone());
        let open = self.0.open_now.fetch_add(1, Ordering::AcqRel) + 1;
        self.0.most_open.fetch_max(open, Ordering::AcqRel);
        Ok(OpenedSource {
            source: Box::new(PhoneCamera {
                pattern: SyntheticSource::new(width, height, 30),
                refused: id == "refused",
                dark: id == "dark",
                cameras: Arc::clone(&self.0),
            }),
            device: None,
            scaler: None,
            preview: None,
        })
    }
}

struct PhoneCamera {
    pattern: SyntheticSource,
    /// It says after it was started that it may not be used.
    refused: bool,
    /// It gives no picture and no reason.
    dark: bool,
    cameras: Arc<Cameras>,
}

impl VideoSource for PhoneCamera {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        self.pattern.start(request)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        if self.refused {
            return Err(SourceError::NotAllowed(SourceKind::Camera));
        }
        let frame = self.pattern.next_frame(timeout)?;
        Ok(frame.filter(|_| !self.dark))
    }

    fn stop(&mut self) {
        self.cameras.stopped.fetch_add(1, Ordering::AcqRel);
        self.pattern.stop();
    }
}

impl Drop for PhoneCamera {
    fn drop(&mut self) {
        self.cameras.open_now.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Phone {
    client: Client,
    cameras: Arc<Cameras>,
    video: VideoControl,
    session: SessionId,
    reader: SessionReader,
}

impl Phone {
    fn state(&self) -> Arc<SessionState> {
        self.client.state(self.session)
    }

    fn open(&self) -> usize {
        self.cameras.open_now.load(Ordering::Acquire)
    }

    fn handle(&self) -> SessionHandle {
        let handle = self.client.engine.session(self.session);
        handle.expect("the session")
    }

    /// How many keyframes the camera has sent.
    fn keyframes(&self) -> u64 {
        let sample = self.handle().video_diagnostics();
        let camera = sample
            .sent
            .iter()
            .find(|sent| sent.kind == ShareKind::Camera);
        camera.map_or(0, |sent| sent.stats.keyframes_sent)
    }

    /// How many frames the server has whole.
    fn delivered(&self) -> u64 {
        self.handle().video_diagnostics().counters.frames_delivered
    }

    async fn until(&self, what: &str, holds: impl Fn() -> bool) {
        soon(async {
            while !holds() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        assert!(holds(), "{what}");
    }
}

/// What the camera is shared as, and what its preview runs as.
const CAMERA: ShareSettings = ShareSettings {
    codec: Codec::H264,
    max_height: Some(360),
    ..ShareSettings::camera()
};
const FORMAT: CameraFormat = CameraFormat {
    max_height: Some(360),
    fps: CAMERA.fps,
};

fn camera(name: &str) -> Camera {
    Camera {
        name: name.to_owned(),
        source: named(name),
        modes: Vec::new(),
    }
}

/// A client in a room of `server` with its camera at the front on.
async fn with_its_camera_on(server: &RoomServer, seed: u8) -> Phone {
    let cameras = Arc::new(Cameras::default());
    let host = VideoHost::new(
        Codecs::software(),
        CodecSet::of(Codec::H264),
        PhoneCameras(Arc::clone(&cameras)),
    );
    let client = Client::with_video(seed, host);
    let session = client.join_link(&server.link()).await;
    let handle = client.engine.session(session).expect("the session");
    let video = client.engine.video();
    soon(handle.join_voice(LOBBY, &video.decode_codecs()))
        .await
        .expect("joined");
    let mut reader = client.reader(session);
    wait_for(&mut reader, |state| state.own_voice_state().is_some()).await;
    soon(video.share(session, named("front"), CAMERA))
        .await
        .expect("the camera goes live");
    wait_for(&mut reader, |state| announced(state) == Some((640, 360))).await;
    Phone {
        client,
        cameras,
        video,
        session,
        reader,
    }
}

/// The size the camera is announced with.
fn announced(state: &SessionState) -> Option<(u32, u32)> {
    let streams = state.streams.values();
    let mut cameras = streams.filter(|stream| stream.own && stream.kind == ShareKind::Camera);
    cameras.next().map(|stream| (stream.width, stream.height))
}

fn shared(state: &SessionState) -> Option<(ShareSource, Option<u32>)> {
    let share = state.shares.get(ShareKind::Camera)?;
    assert_eq!(share.phase, SharePhase::Live);
    Some((share.source.clone(), share.track_id))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_share_goes_on_with_the_other_camera_under_the_same_track() {
    let server = RoomServer::start(231, "Stage");
    let mut phone = with_its_camera_on(&server, 232).await;
    let (source, track) = shared(&phone.state()).expect("the share");
    assert_eq!(source, named("front"));

    // The answer comes with the first picture; the row names the camera.
    soon(phone.video.turn_camera(phone.session, named("back")))
        .await
        .expect("it turns");
    wait_for(&mut phone.reader, |state| {
        shared(state) == Some((named("back"), track))
    })
    .await;
    // An upright picture goes out as high as it is, not squeezed under the
    // height the user chose for a wide one.
    wait_for(&mut phone.reader, |state| {
        announced(state) == Some((360, 640))
    })
    .await;
    assert_eq!(phone.cameras.opened(), ["front", "back"]);
    assert_eq!(phone.cameras.most_open.load(Ordering::Acquire), 1);

    // The camera that runs already is no turn.
    soon(phone.video.turn_camera(phone.session, named("back")))
        .await
        .expect("it is there");
    assert_eq!(phone.cameras.opened().len(), 2);

    soon(phone.video.stop_share(phone.session, ShareKind::Camera))
        .await
        .expect("off");
    wait_for(&mut phone.reader, |state| {
        !state.shares.contains(ShareKind::Camera)
    })
    .await;
    soon(async {
        while phone.cameras.open_now.load(Ordering::Acquire) != 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert_eq!(phone.cameras.stopped.load(Ordering::Acquire), 2);
    let none = soon(phone.video.turn_camera(phone.session, named("front"))).await;
    assert!(matches!(none, Err(VideoError::NotSharing)), "{none:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_that_does_not_run_gives_the_one_before_back() {
    let server = RoomServer::start(233, "Stage");
    let mut phone = with_its_camera_on(&server, 234).await;
    let before = shared(&phone.state()).expect("the share");
    for (name, error) in [
        ("held", SourceError::InUse(SourceKind::Camera)),
        ("refused", SourceError::NotAllowed(SourceKind::Camera)),
    ] {
        let turned = soon(phone.video.turn_camera(phone.session, named(name))).await;
        assert_eq!(turned, Err(VideoError::Source(error)));
        assert_eq!(phone.cameras.opened().last().expect("one"), "front");
        assert_eq!(shared(&phone.state()), Some(before.clone()));
    }
    // It still delivers, and turns to one that works.
    soon(phone.video.turn_camera(phone.session, named("back")))
        .await
        .expect("it turns");
    wait_for(&mut phone.reader, |state| {
        announced(state) == Some((360, 640))
    })
    .await;
    assert_eq!(phone.cameras.most_open.load(Ordering::Acquire), 1);
    let screen = ShareSource::Screen { id: 1 };
    let refused = soon(phone.video.turn_camera(phone.session, screen)).await;
    assert!(matches!(refused, Err(VideoError::Source(_))), "{refused:?}");
}

/// Why the share ended.
async fn why_it_ended(changes: &mut ChangeStream) -> ShareEnd {
    soon(async {
        loop {
            let Some(Update::Batch(batch)) = changes.next().await else {
                continue;
            };
            for change in batch.changes.iter() {
                if let Change::ShareEnded { reason, .. } = change {
                    return reason.clone();
                }
            }
        }
    })
    .await
}

/// A viewer has just got a keyframe, and gets no second one for a second; the
/// other camera begins with one all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_camera_begins_with_a_keyframe_whoever_asked_just_before() {
    let server = RoomServer::start(239, "Stage");
    let phone = with_its_camera_on(&server, 240).await;
    let track = shared(&phone.state()).and_then(|(_, track)| track);
    let mut request = Vec::new();
    KeyframeRequest {
        track: TrackId(track.expect("the track")),
        reason: KeyframeReason::LOSS,
    }
    .encode(&mut request);
    phone
        .until("the keyframe it began with", || phone.keyframes() > 0)
        .await;
    let before = phone.keyframes();
    assert!(server.inject(FIRST_USER, request.into()));
    phone
        .until("the keyframe of the viewer", || phone.keyframes() > before)
        .await;
    let asked_for = phone.keyframes();
    soon(phone.video.turn_camera(phone.session, named("beside")))
        .await
        .expect("it turns");
    phone
        .until("a keyframe of the other", || phone.keyframes() > asked_for)
        .await;
}

/// The user turns the camera off while the other one is waited for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_that_is_stopped_while_it_turns_lets_go_of_every_camera() {
    let server = RoomServer::start(241, "Stage");
    let mut phone = with_its_camera_on(&server, 242).await;
    let turning = phone.video.turn_camera(phone.session, named("dark"));
    let stopping = async {
        phone
            .until("the other camera", || phone.cameras.opened().len() == 2)
            .await;
        phone
            .video
            .stop_share(phone.session, ShareKind::Camera)
            .await
    };
    let (turned, stopped) = soon(async { tokio::join!(turning, stopping) }).await;
    assert_eq!((turned, stopped), (Err(VideoError::Stopped), Ok(())));
    wait_for(&mut phone.reader, |state| {
        !state.shares.contains(ShareKind::Camera)
    })
    .await;
    phone.until("both are closed", || phone.open() == 0).await;
    // The one before did not come back for it, and the next share is as any.
    assert_eq!(phone.cameras.opened(), ["front", "dark"]);
    soon(phone.video.share(phone.session, named("back"), CAMERA))
        .await
        .expect("the camera goes live");
    assert_eq!(phone.cameras.most_open.load(Ordering::Acquire), 1);
}

/// The server stops frames while the camera turns: the share holds, as ever,
/// and goes on with the other camera.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_refuses_frames_during_a_turn_does_not_undo_it() {
    let server = RoomServer::start(243, "Stage");
    let mut phone = with_its_camera_on(&server, 244).await;
    let (_, track) = shared(&phone.state()).expect("the share");
    server.stop_frames(2);
    soon(phone.video.turn_camera(phone.session, named("back")))
        .await
        .expect("it turns");
    wait_for(&mut phone.reader, |state| {
        announced(state) == Some((360, 640))
    })
    .await;
    assert_eq!(shared(&phone.state()), Some((named("back"), track)));
    let delivered = phone.delivered();
    phone
        .until("frames of the other", || phone.delivered() > delivered)
        .await;
}

/// The server does not take the size of the other camera: the share ends with
/// that reason, and no camera stays on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_refuses_the_other_camera_ends_the_share() {
    let server = RoomServer::start(245, "Stage");
    let phone = with_its_camera_on(&server, 246).await;
    let mut changes = phone.reader.changes();
    server.refuse_announcements(1, StatusCode::LimitExceeded);
    soon(phone.video.turn_camera(phone.session, named("back")))
        .await
        .expect("it gives pictures before the server has a say");
    let reason = why_it_ended(&mut changes).await;
    assert_eq!(reason, ShareEnd::Limit(LimitKind::MaxVideoHeight));
    phone.until("both are closed", || phone.open() == 0).await;
    let none = soon(phone.video.turn_camera(phone.session, named("front"))).await;
    assert_eq!(none, Err(VideoError::NotSharing));
}

/// A preview that is started while a share takes the camera over does not open
/// a second one, and the share does not wait for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_preview_does_not_come_between_a_camera_and_its_share() {
    let server = RoomServer::start(247, "Stage");
    let phone = with_its_camera_on(&server, 248).await;
    let video = &phone.video;
    for (previewed, opened) in [("front", "front"), ("back", "front")] {
        soon(video.stop_share(phone.session, ShareKind::Camera))
            .await
            .expect("off");
        phone.until("it is closed", || phone.open() == 0).await;
        video
            .start_camera_preview(&camera(previewed), FORMAT)
            .expect("it starts");
        let mut state = video.camera_preview();
        let runs = state.wait_for(|state| *state == CameraPreviewState::Running);
        soon(runs).await.expect("the engine lives");

        let share = video.share(phone.session, named("front"), CAMERA);
        let preview = async { video.start_camera_preview(&camera("beside"), FORMAT) };
        let (shared, refused) = soon(async { tokio::join!(biased; share, preview) }).await;
        assert_eq!(shared, Ok(()));
        assert_eq!(refused, Err(SourceError::InUse(SourceKind::Camera)));
        assert_eq!(phone.cameras.opened().last().expect("one"), opened);
        assert!(!phone.cameras.opened().contains(&"beside".to_owned()));
    }
    assert_eq!(phone.cameras.most_open.load(Ordering::Acquire), 1);
}

/// The connection is lost before the camera of the preview gets into the room.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_without_a_connection_lets_go_of_the_camera() {
    let server = RoomServer::start(249, "Stage");
    let mut phone = with_its_camera_on(&server, 250).await;
    server.shutdown().await;
    wait_for(&mut phone.reader, |state| {
        state.connection != ConnectionState::Connected
    })
    .await;
    phone.until("it is closed", || phone.open() == 0).await;
    let video = &phone.video;
    video
        .start_camera_preview(&camera("front"), FORMAT)
        .expect("it starts");
    let mut state = video.camera_preview();
    let runs = state.wait_for(|state| *state == CameraPreviewState::Running);
    soon(runs).await.expect("the engine lives");
    let refused = soon(video.share(phone.session, named("front"), CAMERA)).await;
    assert_eq!(refused, Err(VideoError::NotConnected));
    phone
        .until("it is closed again", || phone.open() == 0)
        .await;
}

/// The camera that was turned to does not open, and the one before does not
/// any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_whose_cameras_are_all_gone_ends_with_the_reason() {
    let server = RoomServer::start(235, "Stage");
    let mut phone = with_its_camera_on(&server, 236).await;
    let mut changes = phone.reader.changes();
    phone.cameras.front_is_gone.store(true, Ordering::Release);
    let turned = soon(phone.video.turn_camera(phone.session, named("held"))).await;
    let held = SourceError::InUse(SourceKind::Camera);
    assert_eq!(turned, Err(VideoError::Source(held)));
    let reason = why_it_ended(&mut changes).await;
    let gone = SourceError::Closed(SourceKind::Camera);
    assert_eq!(reason, ShareEnd::Source(gone));
    wait_for(&mut phone.reader, |state| {
        !state.shares.contains(ShareKind::Camera)
    })
    .await;
}

/// One turn at a time, and a camera without a picture is not waited for
/// for ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_without_a_picture_is_given_up() {
    let server = RoomServer::start(237, "Stage");
    let phone = with_its_camera_on(&server, 238).await;
    let before = shared(&phone.state());
    let turning = phone.video.turn_camera(phone.session, named("dark"));
    let second = async {
        while phone.cameras.opened().len() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        phone.video.turn_camera(phone.session, named("back")).await
    };
    let (turned, second) = soon(async { tokio::join!(turning, second) }).await;
    assert!(matches!(second, Err(VideoError::Busy)), "{second:?}");
    let dark = SourceError::Unavailable("the camera gives no picture");
    assert_eq!(turned, Err(VideoError::Source(dark)));
    assert_eq!(phone.cameras.opened(), ["front", "dark", "front"]);
    assert_eq!(shared(&phone.state()), before);
}
