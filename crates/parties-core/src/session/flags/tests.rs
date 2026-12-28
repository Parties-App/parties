//! What a press does to the voice in the very round that takes it. The task of
//! a session is made here and not run: the test takes its steps one by one, so
//! that nothing depends on which input `select!` looks at first.

use core::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use parties_audio::ring::{AudioPacket, QueueConsumer, QueueProducer};
use parties_audio::worker::IncomingPacket;
use parties_identity::{Host, SigningKey};
use parties_perm::Permissions;
use parties_proto::ids::TrackId;
use parties_proto::media::{AudioFlags, AudioHeader};
use parties_proto::v2::{
    AuthOk, Channel, ChannelKind, ChannelPermissions, JoinRequirements, Member, Ready, Track,
    TrackKind, VoiceState,
};
use parties_store::{MemoryKeystore, PartyAddress, Store};
use parties_transport::handshake::client::{Authentication, ClientInfo, Login, ServerCheck};
use parties_transport::handshake::server::{Admission, AdmissionRequest, ServerInfo};
use parties_transport::{
    ClientConfig, ClientEndpoint, ClientSession, ReadyFrames, ServerConfig, ServerEndpoint,
    ServerIdentity, ServerTrust,
};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use super::super::task::Outputs;
use super::super::wire::Wire;
use super::*;
use crate::engine::{Engine, SessionId};
use crate::platform::HeadlessPlatform;
use crate::state::SessionState;

const HERE: SessionId = SessionId(1);
const ELSEWHERE: SessionId = SessionId(2);
const ME: u64 = 7;
const MY_SESSION: u64 = 70;
const MY_TRACK: u32 = 5;
const LOBBY: u64 = 50;

/// The user is in the lobby and has the microphone.
struct InTheLobby {
    task: SessionTask,
    live: Live,
    /// The end of the audio worker: it encodes what the test says.
    encoded: QueueProducer<AudioPacket>,
    _received: QueueConsumer<IncomingPacket>,
    _engine: Engine,
    _server: JoinHandle<()>,
}

impl InTheLobby {
    async fn new() -> Self {
        let (session, server) = signed_in().await;
        let engine = engine();
        let shared = engine.shared();
        let (received, encoded) = shared.audio.test_queues();
        let address = PartyAddress::new(Host::parse("voice.example.org").expect("a name"), 7800);
        let state = SessionState::new(
            key().public_key(),
            address.expect("an address"),
            None,
            ready(),
            &session.accepted,
        );
        let press = shared.voice_pressed(HERE, true);
        shared.voice_arrived(HERE, press);
        assert!(shared.voice_joined(HERE, LOBBY, press));

        let outputs = Outputs {
            snapshot: watch::Sender::new(Arc::new(state.clone())),
            changes: broadcast::Sender::new(16),
            diagnostics: watch::Sender::default(),
            chat_diagnostics: watch::Sender::default(),
            video_diagnostics: watch::Sender::default(),
            session_diagnostics: watch::Sender::default(),
        };
        let (_, commands) = mpsc::channel(1);
        let mut task = SessionTask::new(HERE, shared, commands, state, outputs);
        task.state.voice.channel_id = Some(LOBBY);
        task.press = press;
        task.wish.stay(press);
        let live = Live {
            connection: session.connection,
            control: session.control_tx,
            wire: Wire::new(),
            broken: None,
        };
        let mut lobby = Self {
            task,
            live,
            encoded,
            _received: received,
            _engine: engine,
            _server: server,
        };
        // The microphone's track is asked for, and the server makes it.
        lobby.end_round();
        let media = &mut lobby.task.media;
        let mut attempts = 0..=1;
        let asked = attempts.find(|attempt| media.awaits_track(*attempt));
        media.published(asked.expect("asked for"), Ok(&track()), true);
        lobby.task.media_stale = true;
        lobby.end_round();
        lobby.encode();
        assert!(lobby.leaves(), "the user speaks");
        lobby
    }

    /// What the loop of a session does after each of its inputs.
    fn end_round(&mut self) {
        self.task.sync_media(&mut self.live);
        self.task.publish();
    }

    /// The user presses mute; the session hears of it later.
    fn press(&self, muted: bool) -> PressNumber {
        self.task.shared.flags_pressed(Some(muted), None)
    }

    /// The round in which the session takes a press of mute. Returns the
    /// answer the caller waits for.
    fn take(&mut self, number: PressNumber, muted: bool) -> oneshot::Receiver<Reported> {
        let (reply, answer) = oneshot::channel();
        let press = FlagsPress {
            number,
            muted: Some(muted),
            deafened: None,
            taken: oneshot::channel().0,
            reply,
        };
        self.task.change_flags(&mut self.live, press);
        self.end_round();
        answer
    }

    /// The round in which the server refuses the press `number`, an unmute.
    fn refuse(&mut self, number: PressNumber) -> Reported {
        let (reply, mut answer) = oneshot::channel();
        let press = AskedPress {
            number,
            room: LOBBY,
            turns_off: true,
        };
        self.task
            .flags_answered(reply, press, Err(RequestError::TooLarge));
        self.end_round();
        answer.try_recv().expect("answered")
    }

    fn encode(&mut self) {
        let header = AudioHeader {
            track: TrackId(0),
            seq: 0,
            timestamp: 0,
            flags: AudioFlags::EMPTY,
            level: 20,
        };
        let packet = AudioPacket::new(header, &[1; 40]).expect("a short payload");
        let packet = packet.made_for(self.task.shared.audio.outlet());
        self.encoded.push(packet).expect("room");
    }

    /// Whether the packet that waits for the session leaves with its next step.
    fn leaves(&mut self) -> bool {
        let (sent, withheld) = self.counts();
        self.task.send_voice(&mut self.live);
        let after = self.counts();
        let left = after == (sent + 1, withheld);
        assert!(left || after == (sent, withheld + 1), "{after:?}");
        left
    }

    /// How many packets were sent and withheld.
    fn counts(&mut self) -> (u64, u64) {
        let audio = &self.task.shared.audio;
        let sample = self.task.media.diagnostics(None, audio, true);
        let sample = sample.expect("forced");
        (sample.sent, sample.withheld)
    }
}

type Reported = Result<(), RequestError>;

fn key() -> SigningKey {
    SigningKey::from_seed(&[1; 32])
}

fn client_info() -> ClientInfo {
    ClientInfo {
        name: "parties-core tests".to_owned(),
        version: "0".to_owned(),
        platform: "test".to_owned(),
    }
}

fn engine() -> Engine {
    let platform = HeadlessPlatform::new(Arc::new(MemoryKeystore::new()), client_info());
    let store = Store::open_in_memory().expect("a database in memory");
    Engine::new(Arc::new(platform), store).expect("inside a runtime")
}

fn ready() -> Ready {
    Ready {
        me: Some(Member {
            user_id: ME,
            ..Member::default()
        }),
        channels: vec![Channel {
            id: LOBBY,
            kind: ChannelKind::Voice as i32,
            ..Channel::default()
        }],
        channel_permissions: vec![ChannelPermissions {
            channel_id: LOBBY,
            permissions: Permissions::SPEAK.bits(),
        }],
        voice_states: vec![VoiceState {
            session_id: MY_SESSION,
            user_id: ME,
            channel_id: LOBBY,
            ..VoiceState::default()
        }],
        ..Ready::default()
    }
}

fn track() -> Track {
    Track {
        id: MY_TRACK,
        session_id: MY_SESSION,
        user_id: ME,
        channel_id: LOBBY,
        kind: TrackKind::Voice as i32,
        ..Track::default()
    }
}

/// A connection to a server that lets everybody in and says nothing after.
async fn signed_in() -> (ClientSession, JoinHandle<()>) {
    let local = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let identity = ServerIdentity::self_signed(Arc::new(key())).expect("a certificate");
    let server = ServerEndpoint::bind(local, identity, ServerConfig::default()).expect("a socket");
    let address = server.local_addr().expect("bound");
    let info = ServerInfo::new("Night Shift", JoinRequirements::default()).expect("a short name");
    let serving = tokio::spawn(async move {
        let mut policy = |_: AdmissionRequest| async {
            let ok = AuthOk {
                user_id: ME,
                session_id: MY_SESSION,
                picture_wanted: false,
            };
            Admission::admit(ok, ReadyFrames::split(ready()).expect("a small snapshot"))
        };
        let incoming = server.accept().await.expect("a client");
        let served = incoming.accept().handshake(&info, &mut policy).await;
        let served = served.expect("signed in");
        served.connection.closed().await;
    });

    let client = ClientEndpoint::bind(local, ClientConfig::default()).expect("a socket");
    let trust = ServerTrust::pinned(key().public_key());
    let connected = client.connect(address, &trust).await;
    let ServerCheck::Trusted(server) = connected.expect("connected") else {
        panic!("the key is pinned");
    };
    let greeted = server.hello(&client_info()).await.expect("greeted");
    let user = SigningKey::from_seed(&[2; 32]);
    let answer = greeted.authenticate(&user, &Login::default()).await;
    match answer.expect("answered") {
        Authentication::Accepted(session) => (*session, serving),
        Authentication::Refused(refused) => panic!("refused: {}", refused.refusal),
    }
}

#[tokio::test]
async fn a_mute_closes_the_voice_in_the_round_that_takes_it() {
    let mut lobby = InTheLobby::new().await;
    lobby.encode();
    let mute = lobby.press(true);
    let answer = lobby.take(mute, true).try_recv();
    assert_eq!(answer.expect("nobody is waited for"), Ok(()));
    assert!(!lobby.task.shared.audio.may_send(), "the route is closed");
    assert!(!lobby.leaves());
}

/// The session of the room has not heard of the press: it is of another
/// session, or its own has not come to it.
#[tokio::test]
async fn nothing_leaves_after_a_mute_the_session_has_not_come_to() {
    let mut lobby = InTheLobby::new().await;
    lobby.encode();
    let mute = lobby.press(true);
    let shared = Arc::clone(&lobby.task.shared);
    assert!(!shared.take_flags_press(ELSEWHERE, mute, Some(true), None));
    assert!(!lobby.leaves());
}

#[tokio::test]
async fn a_refused_unmute_closes_the_voice_in_the_round_of_the_answer() {
    let mut lobby = InTheLobby::new().await;
    let mute = lobby.press(true);
    lobby.take(mute, true);
    let unmute = lobby.press(false);
    let mut answer = lobby.take(unmute, false);
    assert!(answer.try_recv().is_err(), "the server is asked");
    lobby.encode();
    assert!(lobby.leaves(), "open at once");

    lobby.encode();
    assert!(lobby.refuse(unmute).is_err());
    assert!(!lobby.task.shared.audio.may_send(), "the route is closed");
    assert!(!lobby.leaves());
}
