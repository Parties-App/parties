//! Where a phone hears a voice room: what the user chose for this stay in it,
//! and how each stay ends (`docs/architecture/18-ios-client.md`, "Where the
//! room is heard").

mod support;

use parties_audio::device::virtual_device::VirtualBackend;
use parties_audio::device::{DeviceList, Direction};
use parties_core::{
    AudioControl, CallDeviceKind, DeviceChoice, DeviceId, DeviceInfo, ServerRef, SessionId,
};
use parties_proto::codes::CloseCode;
use parties_store::settings::VoiceSettings;
use support::kept::{Installation, Run};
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

    async fn hears_on(&self, id: &str) {
        let audio = self.audio();
        eventually(id, || {
            let active = audio.state().output.active.clone();
            active.is_some_and(|device| device.id == DeviceId::new(id))
        })
        .await;
    }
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
