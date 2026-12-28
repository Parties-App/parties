//! Push to mute, from the fake keyboard to a real server in the process: the
//! key lifts the mute it made when it goes up, and no other. Whoever has a
//! hand on the mute while the key is down has it from then on.

mod support;

use parties_desktop::services::TrayEvent;
use parties_desktop::services::fake::Fakes;
use parties_desktop::shell::Shell;
use parties_proto::v2::{self, client_frame::Body, event::Body as Event};
use parties_store::settings::{HotkeyAction, Key, Modifiers};
use parties_ui::Command;
use parties_ui::model::RoomId;
use support::{
    CTRL_SHIFT, TestServer, Wire, choose_shortcuts, join_party, make_identity, setup, shows, soon,
    start,
};
use tempfile::TempDir;

/// The key of push to mute, and the one of "Toggle mute" with Ctrl and Shift.
const PUSH: Key = Key::Code(0x56);
const TOGGLE: Key = Key::Code(0x4D);

/// A user on a client with the two shortcuts, and a party whose owner is on
/// the wire.
struct Place {
    server: TestServer,
    owner: Wire,
    shell: Shell,
    fakes: Fakes,
    _dirs: [TempDir; 2],
}

impl Place {
    /// With an identity and no party yet.
    async fn before_the_sign_in(seed: u8) -> Self {
        let dirs = [(); 2].map(|()| tempfile::tempdir().expect("a directory"));
        let server = TestServer::start_with_key(dirs[0].path(), seed);
        let owner = Wire::claim(&server, 1).await;
        let chosen = [
            (HotkeyAction::PushToMute, Modifiers::NONE, PUSH),
            (HotkeyAction::ToggleMute, CTRL_SHIFT, TOGGLE),
        ];
        choose_shortcuts(dirs[1].path(), &chosen);
        let fakes = Fakes::new();
        let shell = start(setup(dirs[1].path(), false), &fakes).await;
        make_identity(&shell).await;
        Self {
            server,
            owner,
            shell,
            fakes,
            _dirs: dirs,
        }
    }

    /// In the voice room of the party.
    async fn in_the_room(seed: u8) -> Self {
        let mut place = Self::before_the_sign_in(seed).await;
        let code = place.owner.create_code().await;
        join_party(&place.shell, code).await;
        place.enter(place.owner.voice_room()).await;
        place
    }

    async fn enter(&self, room: u64) {
        self.press(Command::JoinRoom(RoomId(room)));
        shows(&self.shell.model(), "the user in the room", |state| {
            state.me.room.as_ref().is_some_and(|own| own.id.0 == room)
        })
        .await;
    }

    fn press(&self, command: Command) {
        self.shell.model().dispatch(command);
    }

    async fn is_muted(&self, muted: bool, when: &str) {
        shows(&self.shell.model(), when, |state| state.me.muted == muted).await;
    }

    /// The key goes down, and mutes. Without a window the thread that reads
    /// the keys is the window's for what they do, and has to be through with
    /// it before the hand of the test comes.
    async fn hold(&self) {
        self.fakes.keys.hold(Modifiers::NONE, &[PUSH]);
        self.is_muted(true, "muted by the key").await;
        self.keys_are_read().await;
    }

    /// Gives the thread that reads the keys, which looks every eight
    /// milliseconds, the time to act on them.
    async fn keys_are_read(&self) {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        support::settled(&self.shell).await;
    }

    /// The key goes up, and the mute stays.
    async fn let_go_and_stay_muted(&self, whose: &str) {
        self.fakes.keys.release();
        self.keys_are_read().await;
        let me = self.shell.model().me();
        assert!(me.muted, "the key lifted {whose}");
    }

    /// The key goes up, and the mute goes with it.
    async fn let_go_and_be_heard(&self) {
        self.fakes.keys.release();
        self.is_muted(false, "unmuted as the key goes up").await;
    }

    /// Presses "Toggle mute" on the keyboard while the other key is down.
    async fn toggle_by_shortcut(&self) {
        self.fakes.keys.hold(CTRL_SHIFT, &[PUSH, TOGGLE]);
        self.keys_are_read().await;
        self.fakes.keys.hold(Modifiers::NONE, &[PUSH]);
        self.keys_are_read().await;
    }

    async fn moderator_mutes(&mut self, muted: bool) {
        let user_id = self.shell.model().me().user.0;
        let mute = v2::ServerMute { user_id, muted };
        self.owner.ok(Body::ServerMute(mute)).await;
        shows(&self.shell.model(), "the moderator's word", |state| {
            state.me.server_muted == muted
        })
        .await;
    }

    async fn stop(self) {
        soon(self.shell.stop()).await;
        drop((self.shell, self.owner));
        self.server.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_button_takes_the_mute_from_the_key() {
    let place = Place::in_the_room(220).await;
    place.hold().await;
    place.press(Command::ToggleMute);
    place.is_muted(false, "unmuted by hand").await;
    place.press(Command::ToggleMute);
    place.is_muted(true, "muted by hand").await;
    place.let_go_and_stay_muted("the mute of the button").await;

    // The next press of the key is one of its own again.
    place.press(Command::ToggleMute);
    place.is_muted(false, "unmuted by hand").await;
    place.hold().await;
    place.let_go_and_be_heard().await;

    // Who mutes what the key has muted already means the same.
    place.hold().await;
    place.press(Command::SetMuted(true));
    place.let_go_and_stay_muted("the mute asked for").await;
    place.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_tray_and_the_shortcut_take_the_mute_from_the_key() {
    let place = Place::in_the_room(221).await;
    place.hold().await;
    for muted in [false, true] {
        place.shell.tray_event(TrayEvent::ToggleMute);
        place.is_muted(muted, "toggled from the tray").await;
    }
    place.let_go_and_stay_muted("the mute of the tray").await;

    place.press(Command::ToggleMute);
    place.hold().await;
    for muted in [false, true] {
        place.toggle_by_shortcut().await;
        place.is_muted(muted, "toggled by the shortcut").await;
    }
    place
        .let_go_and_stay_muted("the mute of the shortcut")
        .await;
    place.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moderator_takes_the_mute_from_the_key() {
    let mut place = Place::in_the_room(222).await;
    place.hold().await;
    place.moderator_mutes(true).await;
    place.moderator_mutes(false).await;
    place.let_go_and_stay_muted("a mute a moderator had").await;
    place.press(Command::ToggleMute);
    place.is_muted(false, "unmuted by hand").await;

    // Under a moderator's mute the key mutes nobody, so it lifts nothing.
    place.moderator_mutes(true).await;
    place.fakes.keys.hold(Modifiers::NONE, &[PUSH]);
    place.keys_are_read().await;
    place.moderator_mutes(false).await;
    place.press(Command::ToggleMute);
    place.is_muted(true, "muted by hand").await;
    place.let_go_and_stay_muted("the mute of the button").await;
    place.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_does_not_undeafen() {
    let place = Place::in_the_room(223).await;
    place.hold().await;
    place.press(Command::ToggleDeafen);
    shows(&place.shell.model(), "deafened", |state| state.me.deafened).await;
    place.let_go_and_stay_muted("the end of the sound").await;
    assert!(place.shell.model().me().deafened);

    // Deafened before the key went down: they stay muted too, also once they
    // hear again.
    place.press(Command::SetMuted(false));
    place.is_muted(false, "unmuted by hand").await;
    place.press(Command::ToggleDeafen);
    assert!(place.shell.model().me().deafened);
    place.hold().await;
    place.let_go_and_stay_muted("the end of the sound").await;
    assert!(place.shell.model().me().deafened);
    place.press(Command::ToggleDeafen);
    let me = place.shell.model().me();
    assert!(me.muted && !me.deafened);
    place.stop().await;
}

/// The keys are no longer read, and reported as up. The party is told nothing
/// but that the user left.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_stops_with_the_key_down_opens_no_microphone() {
    let mut place = Place::in_the_room(228).await;
    place.hold().await;
    soon(place.shell.stop()).await;
    let owner = place.owner.session.ready.owner_id;
    let of_the_user = |event: &Event| match event {
        Event::VoiceStateUpdated(update) => {
            update.state.clone().filter(|state| state.user_id != owner)
        }
        _ => None,
    };
    let is_muted = |event: &Event| of_the_user(event).filter(|state| state.self_muted);
    place.owner.event("muted by the key", is_muted).await;
    let next = place.owner.event("what came then", of_the_user).await;
    assert_eq!(next.channel_id, 0, "in the room: {next:?}");
    place.stop().await;
}

/// The key is down all the way through another room, a server that goes away,
/// and in the end up.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_keeps_its_mute_and_no_other_through_rooms_and_a_lost_server() {
    let mut place = Place::in_the_room(224).await;
    let first = place.owner.voice_room();
    place
        .owner
        .ok(Body::CreateChannel(v2::CreateChannel {
            kind: v2::ChannelKind::Voice as i32,
            name: "Late night".to_owned(),
            ..v2::CreateChannel::default()
        }))
        .await;
    let state = shows(&place.shell.model(), "two rooms", |state| {
        state.voice_rooms.len() == 2
    })
    .await;
    let mut rooms = state.voice_rooms.iter().map(|room| room.id.0);
    let second = rooms.find(|id| *id != first).expect("another room");

    place.hold().await;
    place.enter(second).await;
    place.let_go_and_be_heard().await;

    place.hold().await;
    for muted in [false, true] {
        place.press(Command::ToggleMute);
        place.is_muted(muted, "toggled by hand").await;
    }
    place.enter(first).await;
    place.let_go_and_stay_muted("the mute of the button").await;
    place.press(Command::ToggleMute);

    // The room is lost with its server, and the user's mute is not.
    place.hold().await;
    let Place { server, owner, .. } = place;
    drop(owner);
    server.shutdown().await;
    let (shell, fakes) = (place.shell, place.fakes);
    shows(&shell.model(), "the party away", |state| {
        state.reconnecting.is_some()
    })
    .await;
    fakes.keys.release();
    shows(&shell.model(), "unmuted as the key goes up", |state| {
        !state.me.muted
    })
    .await;
    soon(shell.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_that_was_down_before_the_sign_in_muted_nobody() {
    let mut place = Place::before_the_sign_in(225).await;
    place.fakes.keys.hold(Modifiers::NONE, &[PUSH]);
    place.keys_are_read().await;
    assert!(!place.shell.model().me().muted);
    let code = place.owner.create_code().await;
    join_party(&place.shell, code).await;
    place.enter(place.owner.voice_room()).await;
    place.press(Command::ToggleMute);
    place.is_muted(true, "muted by hand").await;
    place.let_go_and_stay_muted("the mute of the button").await;
    place.stop().await;
}

/// Mute is pressed while another party is in front than the one the user
/// talks in, and reaches that one all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_in_another_party_takes_the_mute_from_the_key() {
    let mut place = Place::in_the_room(226).await;
    let dir = tempfile::tempdir().expect("a directory");
    let other = TestServer::start_with_key(dir.path(), 227);
    let mut its_owner = Wire::claim(&other, 2).await;
    let code = its_owner.create_code().await;
    join_party(&place.shell, code).await;

    place.hold().await;
    for muted in [false, true] {
        place.press(Command::ToggleMute);
        place.is_muted(muted, "toggled by hand").await;
    }
    place.let_go_and_stay_muted("the mute of the button").await;
    let owner = place.owner.session.ready.owner_id;
    for muted in [false, true] {
        let told = |event: &Event| match event {
            Event::VoiceStateUpdated(update) => {
                let state = update.state.as_ref()?;
                (state.user_id != owner && state.self_muted == muted).then_some(())
            }
            _ => None,
        };
        place.owner.event("the user's flag", told).await;
    }
    place.stop().await;
    drop(its_owner);
    other.shutdown().await;
}
