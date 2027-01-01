//! Where a phone hears a voice room: what the user chose for this stay in it,
//! what their own camera does to it, and how each stay ends (`docs/architecture/18-ios-client.md`, "Where the
//! room is heard").

mod support;

use core::time::Duration;

use parties_audio::device::virtual_device::VirtualBackend;
use parties_audio::device::{DeviceList, Direction};
use parties_core::{
    AudioControl, CallDeviceKind, DeviceChoice, DeviceId, DeviceInfo, ServerRef, SessionId,
    ShareKind, ShareSettings, ShareSource, SyntheticPattern, VideoControl, VideoError,
};
use parties_proto::codes::CloseCode;
use parties_proto::limits::{RateClass, RateLimit};
use parties_proto::v2::{self, ChannelKind, StatusCode};
use parties_server::net::limits::NetLimits;
use parties_server::net::rate::RateBudgets;
use parties_store::settings::VoiceSettings;
use support::kept::{Installation, Run};
use support::real::RealServer;
use support::room::{RoomServer, STAGE};
use support::voice::{eventually, join};
use support::{LOBBY, soon, wait_for};

/// The devices of a phone, with one that is connected.
fn phone(headset: Option<&str>) -> DeviceList {
    let of_kind = |id: &str, kind| DeviceInfo::new(id, id).of_kind(kind);
    let mut devices = vec![
        of_kind("ear", CallDeviceKind::Earpiece),
        of_kind("speaker", CallDeviceKind::Speaker),
    ];
    devices.extend(headset.map(|id| of_kind(id, CallDeviceKind::Bluetooth)));
    let default = Some(DeviceId::new(headset.unwrap_or("ear")));
    DeviceList { devices, default }
}

/// A user on a phone, in the lobby of a party.
struct User {
    server: RoomServer,
    installation: Installation,
    run: Run,
    session: SessionId,
}

impl User {
    async fn in_the_lobby(seed: u8) -> Self {
        let server = RoomServer::start(seed, "Night Shift");
        let installation = Installation::new(seed);
        let run = installation.start();
        run.devices.set_devices(Direction::Playback, phone(None));
        let session = connect(&run, &server).await;
        join(&run.client, session, LOBBY).await;
        let user = Self {
            server,
            installation,
            run,
            session,
        };
        user.hears_on("ear").await;
        user
    }

    fn audio(&self) -> AudioControl {
        self.run.client.engine.audio()
    }

    fn devices(&self) -> &VirtualBackend {
        &self.run.devices
    }

    async fn chooses_the_speaker(&self) {
        self.audio().hear_the_room_on(DeviceId::new("speaker"));
        self.hears_on("speaker").await;
    }

    fn video(&self) -> VideoControl {
        self.run.client.engine.video()
    }

    async fn shares(&self, camera: ShareSource) -> Result<(), VideoError> {
        let settings = ShareSettings::camera();
        soon(self.video().share(self.session, camera, settings)).await
    }

    async fn turns_the_camera_off(&self) {
        let video = self.video();
        let off = video.stop_share(self.session, ShareKind::Camera);
        soon(off).await.expect("off");
    }

    /// The sound is at `id` and was nowhere else since `opened` was read.
    async fn stayed_on(&self, id: &str, opened: u32) {
        // Longer than the devices take to follow.
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.hears_on(id).await;
        assert_eq!(self.devices().opened(Direction::Playback), opened);
    }

    async fn hears_on(&self, id: &str) {
        let audio = self.audio();
        eventually(id, || {
            let active = audio.state().output.active.clone();
            active.is_some_and(|device| device.id == DeviceId::new(id))
        })
        .await;
    }
}

/// A camera of the user, and with another height another one.
fn camera(height: u32) -> ShareSource {
    ShareSource::Synthetic(SyntheticPattern {
        kind: ShareKind::Camera,
        width: 320,
        height,
        fps: 15,
        detail: 0,
    })
}

async fn connect(run: &Run, server: &RoomServer) -> SessionId {
    let link = ServerRef::link(&server.link()).expect("a link");
    run.connect(link).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_choice_ends_when_the_room_is_left_and_is_never_saved() {
    let user = User::in_the_lobby(60).await;
    user.chooses_the_speaker().await;
    assert_eq!(user.audio().state().output.choice, DeviceChoice::Default);

    let engine = &user.run.client.engine;
    let handle = engine.session(user.session).expect("the session");
    soon(handle.leave_voice()).await.expect("left");
    join(&user.run.client, user.session, LOBBY).await;
    user.hears_on("ear").await;

    user.chooses_the_speaker().await;
    user.run.close().await;
    let saved = user.installation.store().voice_settings();
    let saved = saved.expect("the settings are read");
    assert_eq!(saved.output_device, VoiceSettings::default().output_device);
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_choice_ends_with_the_change_to_another_room() {
    let user = User::in_the_lobby(63).await;
    user.chooses_the_speaker().await;
    join(&user.run.client, user.session, STAGE).await;
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connection_that_comes_back_leaves_the_choice_and_the_stream_their_way() {
    let user = User::in_the_lobby(66).await;
    let mut reader = user.run.client.reader(user.session);
    for by_a_stream in [false, true] {
        if by_a_stream {
            user.audio().hear_the_room_on(DeviceId::new("ear"));
            user.hears_on("ear").await;
            user.audio().opened_a_stream();
            user.hears_on("speaker").await;
        } else {
            user.chooses_the_speaker().await;
        }
        let before = user.run.client.state(user.session).server_session_id;
        user.server.close_all(CloseCode::ServerShutdown);
        wait_for(&mut reader, |state| {
            state.connection.is_connected()
                && state.server_session_id != before
                && state.own_voice_state().is_some()
        })
        .await;
        user.hears_on("speaker").await;
    }
    user.audio().closed_the_stream();
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_choice_ends_with_a_kick() {
    let user = User::in_the_lobby(69).await;
    user.chooses_the_speaker().await;
    let mut reader = user.run.client.reader(user.session);
    user.server.close_all(CloseCode::Kicked);
    wait_for(&mut reader, |state| !state.connection.is_connected()).await;
    let engine = &user.run.client.engine;
    assert!(engine.reconnect(user.session).await, "a known session");
    wait_for(&mut reader, |state| state.connection.is_connected()).await;
    join(&user.run.client, user.session, LOBBY).await;
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_headset_takes_the_sound_and_leaves_it_at_the_ear() {
    let user = User::in_the_lobby(72).await;
    user.chooses_the_speaker().await;
    let with = |headset| {
        user.devices()
            .set_devices(Direction::Playback, phone(headset))
    };
    with(Some("headset"));
    user.hears_on("headset").await;
    with(None);
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_own_camera_is_loud_while_it_is_live_in_the_room() {
    let user = User::in_the_lobby(75).await;
    user.shares(camera(180)).await.expect("live");
    user.hears_on("speaker").await;
    user.turns_the_camera_off().await;
    user.hears_on("ear").await;

    // Beside a stream it is one of two reasons.
    user.audio().opened_a_stream();
    user.hears_on("speaker").await;
    user.shares(camera(180)).await.expect("live");
    let opened = user.devices().opened(Direction::Playback);
    user.turns_the_camera_off().await;
    user.stayed_on("speaker", opened).await;
    user.audio().closed_the_stream();
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_camera_that_did_not_begin_leaves_the_sound_at_the_ear() {
    let user = User::in_the_lobby(78).await;
    let opened = user.devices().opened(Direction::Playback);
    user.server
        .refuse_tracks(Some(StatusCode::PermissionDenied));
    let refused = user.shares(camera(180)).await;
    assert!(
        matches!(refused, Err(VideoError::Request(_))),
        "{refused:?}"
    );
    user.server.refuse_tracks(None);
    let gone = ShareSource::Camera { id: "gone".into() };
    let failed = user.shares(gone).await;
    assert!(matches!(failed, Err(VideoError::Source(_))), "{failed:?}");
    user.stayed_on("ear", opened).await;
    user.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn turning_the_camera_round_does_not_move_the_sound() {
    let user = User::in_the_lobby(81).await;
    user.shares(camera(180)).await.expect("live");
    user.hears_on("speaker").await;
    let opened = user.devices().opened(Direction::Playback);
    let turns_to = async |height| {
        let video = user.video();
        let turned = video.turn_camera(user.session, camera(height));
        soon(turned).await.expect("it turns");
    };
    turns_to(240).await;
    user.stayed_on("speaker", opened).await;

    // What was chosen meanwhile stays.
    user.audio().hear_the_room_on(DeviceId::new("ear"));
    user.hears_on("ear").await;
    let opened = user.devices().opened(Direction::Playback);
    turns_to(180).await;
    user.stayed_on("ear", opened).await;
    user.server.shutdown().await;
}

/// The session is in the same room again, and the camera is not on again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_connection_ends_the_camera_and_what_it_did() {
    let user = User::in_the_lobby(84).await;
    user.shares(camera(180)).await.expect("live");
    user.hears_on("speaker").await;
    let mut reader = user.run.client.reader(user.session);
    let before = user.run.client.state(user.session).server_session_id;
    user.server.close_all(CloseCode::ServerShutdown);
    let state = wait_for(&mut reader, |state| {
        state.connection.is_connected()
            && state.server_session_id != before
            && state.own_voice_state().is_some()
    })
    .await;
    assert!(state.shares.is_empty(), "nothing is shared by itself");
    user.hears_on("ear").await;
    user.server.shutdown().await;
}

/// A server that puts a leave off for longer than this test takes, once what it
/// takes at once is used up.
fn slow_to_let_go(seed: u8) -> RealServer {
    let join = RateLimit {
        count: 1,
        period: Duration::from_secs(60),
        burst: 12,
    };
    let limits = NetLimits {
        rate_budgets: RateBudgets::default().with(RateClass::Join, join),
        ..NetLimits::default()
    };
    RealServer::start_with_limits(seed, limits)
}

/// The user goes to a room of another party and comes back before their leave
/// was sent: the camera was on all the while.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_comes_back_to_the_room_their_camera_is_on_in_hears_it_loud() {
    let user = User::in_the_lobby(87).await;
    let party = slow_to_let_go(90);
    let owner = ServerRef::link(&party.link(None))
        .expect("a link")
        .with_display_name("Mila")
        .with_join_code(party.owner_code());
    let session = user.run.connect(owner).await;
    let engine = &user.run.client.engine;
    let there = engine.session(session).expect("the session");
    let made = soon(there.request(v2::CreateChannel {
        kind: ChannelKind::Voice as i32,
        name: "stage".to_owned(),
        ..v2::CreateChannel::default()
    }));
    let stage = made.await.expect("a voice room").expect("seen").id;
    soon(there.join_voice(stage, &[])).await.expect("joined");
    let video = user.video();
    let live = video.share(session, camera(180), ShareSettings::camera());
    soon(live).await.expect("live");
    user.hears_on("speaker").await;
    let track = || {
        let state = user.run.client.state(session);
        let share = state.shares.get(ShareKind::Camera);
        share.and_then(|share| share.track_id)
    };
    let before = track();
    assert!(before.is_some(), "it is shared");
    loop {
        let nothing = there.request(v2::UnpublishTrack { track_id: u32::MAX });
        let answer = tokio::time::timeout(Duration::from_millis(400), nothing).await;
        if answer.is_err() {
            break;
        }
    }

    join(&user.run.client, user.session, LOBBY).await;
    user.hears_on("ear").await;
    assert_eq!(track(), before, "the leave was not sent yet");
    soon(there.join_voice(stage, &[])).await.expect("back");
    user.hears_on("speaker").await;
    assert_eq!(track(), before, "the same share");

    soon(video.stop_share(session, ShareKind::Camera))
        .await
        .expect("off");
    user.hears_on("ear").await;
    user.server.shutdown().await;
    party.shutdown().await;
}
