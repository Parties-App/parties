//! What the user presses about their own voice, through the live core, while
//! the server puts off everything else or has not answered the press before
//! (`docs/architecture/08-client-design.md` section 2).

#![cfg(feature = "live")]

mod live_support;

use core::time::Duration;

use live_support::{GENERAL, LOBBY, Live, ME, POLL, Peer, TestServer, channel, snapshot, soon};
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::{self, ChannelKind, Status, StatusCode, event};
use parties_ui::Command;
use parties_ui::live::limits::{
    EFFECT_QUEUE_CAPACITY, MAX_EFFECTS_IN_FLIGHT, MAX_VOICE_EFFECTS_IN_FLIGHT,
};
use parties_ui::model::{MessageId, RoomId};

/// The second voice room.
const STAGE: u64 = 60;

/// The message the reactions are for.
const MESSAGE: u64 = 900;

/// How long the server puts a request off: longer than a test takes.
const PUT_OFF: Duration = Duration::from_secs(20);

/// A client in a party with two voice rooms, and in none of them.
async fn in_the_party() -> (TestServer, Live, Peer) {
    let mut ready = snapshot("Night Shift");
    ready
        .channels
        .push(channel(STAGE, ChannelKind::Voice, "stage"));
    let mut server = TestServer::start(1, ready);
    let live = Live::start().await;
    live.join(&server).await;
    let peer = server.peer().await;
    (server, live, peer)
}

/// The same in the lobby, with a message on show.
async fn in_the_lobby() -> (TestServer, Live, Peer) {
    let (server, live, mut peer) = in_the_party().await;
    let message = v2::Message {
        id: MESSAGE,
        channel_id: GENERAL,
        author_id: 8,
        text: "hello".to_owned(),
        ..v2::Message::default()
    };
    peer.any_bulk().await.history(vec![message], true).await;
    live.until("the message", |state| !state.chat.items.is_empty())
        .await;
    live.dispatch(Command::JoinRoom(RoomId(LOBBY)));
    let (id, room) = join(&mut peer).await;
    assert_eq!(room, LOBBY);
    moved_to(&mut peer, LOBBY).await;
    peer.ok(id, None).await;
    live.until("the user in the lobby", |state| state.me.room.is_some())
        .await;
    (server, live, peer)
}

/// The next request, which joins a room.
async fn join(peer: &mut Peer) -> (u32, u64) {
    peer.expect(|body| match body {
        Body::JoinVoice(join) => Some(join.channel_id),
        _ => None,
    })
    .await
}

async fn moved_to(peer: &mut Peer, channel_id: u64) {
    let state = v2::VoiceState {
        session_id: peer.session_id,
        user_id: ME,
        channel_id,
        ..v2::VoiceState::default()
    };
    peer.event(event::Body::VoiceStateUpdated(v2::VoiceStateUpdated {
        state: Some(state),
    }))
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_does_not_wait_for_the_reactions_that_do() {
    let (_server, live, mut peer) = in_the_lobby().await;
    // As many as the window has under way at once, and all of them are put
    // off.
    let faces = (0x1F600..).filter_map(char::from_u32);
    for face in faces.take(MAX_EFFECTS_IN_FLIGHT) {
        live.dispatch(Command::React {
            message: MessageId(MESSAGE),
            emoji: face.to_string(),
        });
    }
    live.dispatch(Command::ToggleMute);
    let mut reactions = 0;
    let muted = async {
        loop {
            let frame = peer.request().await;
            match frame.body {
                Some(Body::AddReaction(_)) => {
                    reactions += 1;
                    let put_off = Status {
                        code: StatusCode::RateLimited as i32,
                        retry_after_ms: u32::try_from(PUT_OFF.as_millis()).expect("short"),
                        ..Status::default()
                    };
                    peer.status(frame.request_id, put_off).await;
                }
                Some(Body::SetVoiceState(flags)) => break flags.self_muted,
                other => panic!("the client sent another request: {other:?}"),
            }
        }
    };
    let muted = tokio::time::timeout(PUT_OFF / 4, muted)
        .await
        .expect("the mute does not wait for the reactions");
    assert_eq!(muted, Some(true));
    // None was needed to be answered, but the first at least was asked for.
    assert!(reactions <= MAX_EFFECTS_IN_FLIGHT, "{reactions}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn back_to_the_room_one_is_in_before_the_other_let_one_in() {
    let (_server, live, mut peer) = in_the_lobby().await;
    live.dispatch(Command::JoinRoom(RoomId(STAGE)));
    let (id, room) = join(&mut peer).await;
    assert_eq!(room, STAGE);
    // The window still shows the user in the lobby.
    live.dispatch(Command::JoinRoom(RoomId(LOBBY)));
    // The press reaches the session before the server answers the other.
    tokio::time::sleep(Duration::from_millis(50)).await;
    moved_to(&mut peer, STAGE).await;
    peer.ok(id, None).await;
    let (id, room) = soon(join(&mut peer)).await;
    assert_eq!(room, LOBBY, "the last press counts");
    moved_to(&mut peer, LOBBY).await;
    peer.ok(id, None).await;
    let state = live
        .until("the user back in the lobby", |state| {
            let room = state.me.room.as_ref();
            room.is_some_and(|room| room.name == "Lobby")
        })
        .await;
    assert!(state.toasts.is_empty());
}

/// The room the window says the user is on the way into.
fn ahead(live: &Live) -> Option<RoomId> {
    live.state().me.room_ahead().map(|room| room.id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_way_into_a_room_lasts_from_the_press_to_its_answer() {
    let (_server, live, mut peer) = in_the_party().await;
    live.dispatch(Command::JoinRoom(RoomId(LOBBY)));
    assert_eq!(ahead(&live), Some(RoomId(LOBBY)), "in the same call");
    let (id, _) = join(&mut peer).await;
    assert_eq!(ahead(&live), Some(RoomId(LOBBY)));
    peer.refuse(id, StatusCode::PermissionDenied).await;
    let refused = live
        .until("a refused way to end", |state| !state.me.can_leave())
        .await;
    assert_eq!(refused.toasts.len(), 1, "and it is said why");

    live.dispatch(Command::JoinRoom(RoomId(LOBBY)));
    let (id, _) = join(&mut peer).await;
    moved_to(&mut peer, LOBBY).await;
    peer.ok(id, None).await;
    live.until("the user in the lobby", |state| state.me.room.is_some())
        .await;
    assert_eq!(ahead(&live), None);
    // Nothing of the way is left for when a moderator puts them out.
    moved_to(&mut peer, 0).await;
    live.until("the user in no room, and on the way into none", |state| {
        !state.me.can_leave()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_that_found_no_room_in_the_queue_leads_nowhere() {
    let (_server, live, _peer) = in_the_party().await;
    // The server answers none of them. The press that is turned away says so.
    let is_turned_away = (0..20_000).any(|press| {
        let room = if press % 2 == 0 { LOBBY } else { STAGE };
        live.dispatch(Command::JoinRoom(RoomId(room)));
        !live.state().toasts.is_empty()
    });
    assert!(is_turned_away, "the queue never was full");
    assert_eq!(live.state().me.going_into, None);
}

/// One of the two flags of the user, as they press it.
#[derive(Clone, Copy, Debug)]
enum Flag {
    Mute,
    Deafen,
}

impl Flag {
    const fn toggle(self) -> Command {
        match self {
            Self::Mute => Command::ToggleMute,
            Self::Deafen => Command::ToggleDeafen,
        }
    }

    /// As the window shows it.
    fn shown(self, live: &Live) -> bool {
        let me = live.state().me;
        match self {
            Self::Mute => me.muted,
            Self::Deafen => me.deafened,
        }
    }

    /// As the engine has it, which is what the microphone goes by.
    fn held(self, live: &Live) -> bool {
        let engine = live.reader.engine();
        match self {
            Self::Mute => engine.muted,
            Self::Deafen => engine.deafened,
        }
    }

    /// Presses it, and waits until the engine has heard and the window shows
    /// what the engine has.
    async fn press_and_be_heard(self, live: &Live) {
        let wanted = !self.held(live);
        live.dispatch(self.toggle());
        soon(async {
            while self.held(live) != wanted || self.shown(live) != wanted {
                tokio::time::sleep(POLL).await;
            }
        })
        .await;
    }
}

/// Asks for the voice rooms in turn, `times` over.
fn ask_for_rooms(live: &Live, times: usize) {
    for room in [STAGE, LOBBY].into_iter().cycle().take(times) {
        live.dispatch(Command::JoinRoom(RoomId(room)));
    }
}

/// Takes every place of the presses about the user's voice, with joins the
/// server does not answer: the engine does not hear of a press after this
/// one before [`answer_everything`]. Nothing may be owed before. Presses `flag`
/// on the way, so that the queue is known to be empty by then but for one
/// join at most: a press that turns the flag on gives its place back at once.
async fn keep_the_runner_busy(live: &Live, flag: Flag) {
    ask_for_rooms(live, MAX_VOICE_EFFECTS_IN_FLIGHT - 1);
    flag.press_and_be_heard(live).await;
    ask_for_rooms(live, 1);
}

/// Has the window read the sessions: something new of the party is in the
/// state they are read as, and the window shows it.
async fn have_the_sessions_read(live: &Live, peer: &mut Peer, id: u64) {
    let name = format!("news-{id}");
    peer.event(event::Body::ChannelCreated(v2::ChannelCreated {
        channel: Some(channel(id, ChannelKind::Text, &name)),
    }))
    .await;
    live.until("the news of the party", |state| {
        state.text_channels.iter().any(|row| row.name == name)
    })
    .await;
}

/// The server carries out every request from now on, until nothing the user
/// pressed is owed.
async fn answer_everything(live: &Live, peer: &mut Peer) {
    let answering = async {
        loop {
            let frame = peer.request().await;
            if let Some(Body::JoinVoice(join)) = frame.body {
                moved_to(peer, join.channel_id).await;
            }
            peer.ok(frame.request_id, None).await;
        }
    };
    tokio::select! {
        () = answering => {}
        () = live.settled() => {}
    }
}

/// `flag` is pressed so that it is `on`, the window reads the sessions, and
/// only then the engine hears of the press.
async fn a_press_is_not_put_back(flag: Flag, on: bool) {
    let (_server, live, mut peer) = in_the_lobby().await;
    if on {
        // Off by the press on the way, and on by the one that is looked at.
        flag.press_and_be_heard(&live).await;
        answer_everything(&live, &mut peer).await;
    }
    keep_the_runner_busy(&live, flag).await;

    live.dispatch(flag.toggle());
    assert_eq!(flag.shown(&live), on, "at once");
    have_the_sessions_read(&live, &mut peer, 70).await;
    assert_eq!(flag.held(&live), !on, "the engine has not heard of it");
    assert_eq!(flag.shown(&live), on, "the press was put back");

    // Pressed again it is taken back, and not made a second time.
    live.dispatch(flag.toggle());
    have_the_sessions_read(&live, &mut peer, 71).await;
    assert_eq!(flag.shown(&live), !on, "the second press was put back");

    answer_everything(&live, &mut peer).await;
    assert_eq!(flag.held(&live), !on, "what the user pressed last");
    assert_eq!(flag.shown(&live), !on);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_is_not_put_back_by_what_the_engine_had_before_it() {
    a_press_is_not_put_back(Flag::Mute, true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_end_of_a_mute_is_not_put_back_by_what_the_engine_had_before_it() {
    a_press_is_not_put_back(Flag::Mute, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deafen_is_not_put_back_by_what_the_engine_had_before_it() {
    a_press_is_not_put_back(Flag::Deafen, true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_end_of_a_deafen_is_not_put_back_by_what_the_engine_had_before_it() {
    a_press_is_not_put_back(Flag::Deafen, false).await;
}

/// The flags are the user's and the same in every party.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_on_its_way_goes_along_to_another_party() {
    let (_server, live, mut peer) = in_the_party().await;
    let first = live.state().switcher.view;
    let mut other = TestServer::start(2, snapshot("Day Shift"));
    live.join(&other).await;
    live.until("the other party", |state| state.party.name == "Day Shift")
        .await;
    let mut other_peer = other.peer().await;
    let second = live.state().switcher.view;
    live.dispatch(Command::ShowView(first));

    Flag::Mute.press_and_be_heard(&live).await;
    live.settled().await;
    keep_the_runner_busy(&live, Flag::Mute).await;
    live.dispatch(Command::ToggleMute);
    live.dispatch(Command::ShowView(second));
    assert!(Flag::Mute.shown(&live), "the other party did not know");
    have_the_sessions_read(&live, &mut other_peer, 70).await;
    assert!(!Flag::Mute.held(&live), "the engine has not heard of it");
    assert!(Flag::Mute.shown(&live), "the press was put back");

    live.dispatch(Command::ToggleMute);
    answer_everything(&live, &mut peer).await;
    assert!(!Flag::Mute.held(&live), "what the user pressed last");
    assert!(!Flag::Mute.shown(&live));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_that_was_turned_away_is_not_shown() {
    let (_server, live, mut peer) = in_the_lobby().await;
    keep_the_runner_busy(&live, Flag::Mute).await;
    ask_for_rooms(&live, EFFECT_QUEUE_CAPACITY - 4);
    // Off and on in turn until the queue is full: the one before the press
    // that is turned away is in it, and wants the opposite.
    let turned_away = [false, true].into_iter().cycle().take(20).find(|muted| {
        live.dispatch(Command::SetMuted(*muted));
        !live.state().toasts.is_empty()
    });
    let turned_away = turned_away.expect("the queue never was full");
    assert_eq!(Flag::Mute.shown(&live), !turned_away, "in the same call");
    have_the_sessions_read(&live, &mut peer, 70).await;
    assert_eq!(Flag::Mute.shown(&live), !turned_away);

    answer_everything(&live, &mut peer).await;
    assert_eq!(Flag::Mute.held(&live), !turned_away);
    assert_eq!(Flag::Mute.shown(&live), !turned_away);
}

/// The user is muted and deafened, and the server has heard both.
async fn mute_and_deafen(live: &Live, peer: &mut Peer) {
    for flag in [Flag::Mute, Flag::Deafen] {
        flag.press_and_be_heard(live).await;
        let told = |body| match body {
            Body::SetVoiceState(flags) => Some(flags),
            _ => None,
        };
        let (id, _) = peer.expect(told).await;
        peer.ok(id, None).await;
    }
}

/// The window goes by the engine again as soon as the session has the last
/// press, not when the server has answered it. Unmuted, which ends the deafening
/// too, and none of it answered: the engine sends the changes of the flags one
/// after the other, and puts the mute back when its end is refused. A window
/// that waited for the answers would go on showing a microphone that is open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unmute_the_server_refuses_is_taken_back_in_the_window_too() {
    let (_server, live, mut peer) = in_the_lobby().await;
    mute_and_deafen(&live, &mut peer).await;
    Flag::Mute.press_and_be_heard(&live).await;
    let unmute = asked_to_mute(&mut peer).await;
    peer.refuse(unmute, StatusCode::PermissionDenied).await;
    // The engine asks for the other, and hears nothing about it.
    live.until("the mute back, and why", |state| {
        state.me.muted && !state.toasts.is_empty()
    })
    .await;
    assert!(Flag::Mute.held(&live));
    assert!(!Flag::Deafen.shown(&live));
    assert!(!live.core.is_idle(), "the other press waits for an answer");
}

/// A mute needs nobody's leave: the window goes on showing it, and says of no
/// refusal that it failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mute_the_server_refuses_stands_in_the_window_and_is_no_failure() {
    let (_server, live, mut peer) = in_the_lobby().await;
    Flag::Mute.press_and_be_heard(&live).await;
    for _ in 0..2 {
        let told = asked_to_mute(&mut peer).await;
        peer.refuse(told, StatusCode::PermissionDenied).await;
    }
    have_the_sessions_read(&live, &mut peer, 70).await;
    live.settled().await;
    assert!(Flag::Mute.held(&live));
    assert!(Flag::Mute.shown(&live));
    assert!(live.state().toasts.is_empty());
}

/// The next request, which changes the user's mute.
async fn asked_to_mute(peer: &mut Peer) -> u32 {
    let (id, _) = peer
        .expect(|body| match body {
            Body::SetVoiceState(flags) => flags.self_muted,
            _ => None,
        })
        .await;
    id
}
