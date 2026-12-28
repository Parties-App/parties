//! A user with more than one session in a voice room of the real server: one
//! whose client is gone without a goodbye beside the one that came back, and
//! two that both live. What the window of each of them, and that of somebody
//! else, says of the user's mute is what can be heard.
//!
//! No device of the machine is opened: the microphone is fed by the test, and
//! nobody hears the speakers.

#![cfg(feature = "live")]

mod live_support;

use live_support::real::RealServer;
use live_support::sound::tone;
use live_support::video::{claim, invite, join};
use live_support::{Live, Setup, soon};
use parties_audio::device::virtual_device::VirtualBackend;
use parties_identity::JoinLink;
use parties_testkit::relay::{ImpairedRelay, LinkImpairment};
use parties_ui::Command;
use parties_ui::model::{RoomActivity, RoomId, ShellState, UserId};

/// The identity of the user with the sessions: every client that starts with
/// it is the same member.
const ANN: u8 = 0x5A;

/// A client with synthetic audio; the test keeps its microphone.
async fn client(seed: u8, name: &'static str) -> (Live, VirtualBackend) {
    let devices = VirtualBackend::null();
    let live = Live::with(Setup {
        identity: Some(seed),
        name,
        audio: Some(devices.clone()),
        ..Setup::default()
    })
    .await;
    // A sine is noise to the suppressor: it would be taken out.
    live.dispatch(Command::SetNoiseSuppression(false));
    (live, devices)
}

/// A server with its owner in the voice room a new one has.
struct Party {
    server: RealServer,
    owner: Live,
    link: JoinLink,
    room: RoomId,
}

impl Party {
    async fn start(seed: u8) -> Self {
        let server = RealServer::start(seed);
        let (owner, _) = client(seed, "Ben").await;
        claim(&owner, &server).await;
        let link = invite(&owner).await;
        let state = owner
            .until("a voice room", |state| !state.voice_rooms.is_empty())
            .await;
        let room = state.voice_rooms[0].id;
        enters(&owner, room).await;
        Self {
            server,
            owner,
            link,
            room,
        }
    }

    /// Another session of Ann, in the room, by way of `link`.
    async fn ann_by(&self, link: &JoinLink) -> (Live, VirtualBackend) {
        let (ann, microphone) = client(ANN, "Ann").await;
        join(&ann, link).await;
        enters(&ann, self.room).await;
        (ann, microphone)
    }

    /// The flags of the sessions of `user` in voice, muted and deafened, as the
    /// owner's client has been told: the oldest session first.
    fn flags_of(&self, user: UserId) -> Vec<(bool, bool)> {
        let engine = self.owner.reader.engine();
        let session = self.owner.reader.session(engine.sessions[0].id);
        let state = session.expect("the owner's session").snapshot();
        let voices = state.voice_states.values();
        voices
            .filter(|voice| voice.user_id == user.0)
            .map(|voice| (voice.self_muted, voice.self_deafened))
            .collect()
    }

    async fn is_told(&self, user: UserId, flags: &[(bool, bool)]) {
        let what = format!("{flags:?} of the sessions of the user");
        self.owner
            .until(&what, |_| self.flags_of(user) == flags)
            .await;
    }
}

async fn enters(live: &Live, room: RoomId) {
    live.dispatch(Command::JoinRoom(room));
    live.until("their room", |state| {
        state.me.room.as_ref().is_some_and(|own| own.id == room)
    })
    .await;
}

/// `link` with the address of `relay` in place of the server's.
fn through(link: &JoinLink, relay: &ImpairedRelay) -> JoinLink {
    let uri = link.to_uri();
    let (_, rest) = uri.as_str().split_once("//").expect("a scheme");
    let end = rest.find(['/', '#']).expect("a key after the address");
    let link = format!("parties://{}{}", relay.front_addr(), &rest[end..]);
    link.parse().expect("a join link")
}

/// What the lists of the room say of a member, whom they name once.
fn activity(state: &ShellState, user: UserId) -> Option<RoomActivity> {
    let mut rows = state.voice_rooms.first()?.members.iter();
    let row = rows.by_ref().find(|member| member.user == user)?;
    assert!(rows.all(|member| member.user != user), "one row a person");
    Some(row.activity)
}

/// Waits until every window says the same of `user`.
async fn all_say(windows: &[&Live], user: UserId, wanted: RoomActivity) {
    for live in windows {
        live.until("what is heard of the user", |state| {
            activity(state, user) == Some(wanted)
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_died_muted_does_not_mute_the_one_after_it() {
    let party = Party::start(41).await;
    let relay = ImpairedRelay::start(party.server.address, 41).expect("a relay");
    let (gone, _) = party.ann_by(&through(&party.link, &relay)).await;
    let ann = gone.state().me.user;
    gone.dispatch(Command::SetMuted(true));
    all_say(&[&gone, &party.owner], ann, RoomActivity::Muted).await;

    // Nothing of that client reaches the server any more, no goodbye either.
    relay.set_both(LinkImpairment {
        loss: 1.0,
        ..LinkImpairment::NONE
    });
    let (back, microphone) = party.ann_by(&party.link).await;
    let both = [(true, false), (false, false)];
    party.is_told(ann, &both).await;
    let windows = [&back, &party.owner];
    assert!(!back.state().me.muted, "a mute is not kept over a start");
    all_say(&windows, ann, RoomActivity::Listening).await;

    // She is heard, and is shown as who is heard.
    microphone.feed_capture(&tone(440.0, 20.0));
    all_say(&windows, ann, RoomActivity::Speaking).await;
    let flags = party.flags_of(ann);
    assert_eq!(flags, both, "it took until the dead session was gone");

    drop((gone, relay));
    for live in [back, party.owner] {
        soon(live.core.stop()).await;
    }
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_two_sessions_the_lists_say_what_is_heard() {
    let party = Party::start(43).await;
    let (computer, _) = party.ann_by(&party.link).await;
    let (phone, _) = party.ann_by(&party.link).await;
    let ann = computer.state().me.user;
    party.is_told(ann, &[(false, false); 2]).await;
    let windows = [&computer, &phone, &party.owner];

    // Whichever of the two came first: one that is open is heard.
    for (muted, open) in [(&computer, &phone), (&phone, &computer)] {
        muted.dispatch(Command::SetMuted(true));
        open.dispatch(Command::SetMuted(true));
        all_say(&windows, ann, RoomActivity::Muted).await;
        open.dispatch(Command::SetMuted(false));
        all_say(&windows, ann, RoomActivity::Listening).await;
        // The buttons of each client say what that client does.
        assert!(muted.state().me.muted && !open.state().me.muted);
    }

    // Deafened on both is deafened; on one, the user still hears.
    for session in [&computer, &phone] {
        session.dispatch(Command::SetMuted(true));
    }
    computer.dispatch(Command::ToggleDeafen);
    party.is_told(ann, &[(true, true), (true, false)]).await;
    all_say(&windows, ann, RoomActivity::Muted).await;
    phone.dispatch(Command::ToggleDeafen);
    all_say(&windows, ann, RoomActivity::Deafened).await;

    for live in [computer, phone, party.owner] {
        soon(live.core.stop()).await;
    }
    party.server.shutdown().await;
}
