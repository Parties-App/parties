//! Presses of mute and deafen on two sessions, where the session of the older
//! press comes to it last: the later press counts all the same.
//!
//! The order is forced, not waited for. The runtime has one thread, so the
//! queue of the older press's session can be filled before that session runs.
//! The older press is made then and waits for room; it goes on only when it is
//! polled again, which is after the other session has taken the later one.

use parties_core::limits::COMMAND_QUEUE_CAPACITY;
use parties_core::{FlagsTaken, SessionHandle};
use parties_proto::v2;

use super::*;

#[derive(Clone, Copy, Debug)]
enum Flag {
    Mute,
    Deafen,
}

impl Flag {
    async fn press(self, session: &SessionHandle, on: bool) -> Result<FlagsTaken, RequestError> {
        match self {
            Self::Mute => session.press_flags(Some(on), None).await,
            Self::Deafen => session.press_flags(None, Some(on)).await,
        }
    }

    /// Mute and deafen, when this one is `on` and the other is not.
    const fn alone(self, on: bool) -> (bool, bool) {
        match self {
            Self::Mute => (on, false),
            Self::Deafen => (false, on),
        }
    }
}

impl Two {
    fn handle(&self, site: usize) -> SessionHandle {
        let session = self.client.engine.session(self.session(site));
        session.expect("the session")
    }

    /// The user's mute and deafen.
    fn flags(&self) -> (bool, bool) {
        let engine = self.client.engine.state().engine();
        (engine.muted, engine.deafened)
    }

    /// The flags as a session has them.
    fn flags_of(&self, site: usize) -> (bool, bool) {
        let voice = &self.client.state(self.session(site)).voice;
        (voice.muted, voice.deafened)
    }

    async fn in_the_lobby(seed: u8) -> Self {
        let two = Self::start(seed).await;
        let joined = two.press(Press::Room(0)).await;
        assert_eq!(soon(joined).await.expect("runs"), Ok(()));
        two
    }

    /// Presses `older` on the first session and `later` on the second, which
    /// comes to its press before the first comes to the other.
    async fn press_out_of_order(&self, older: (Flag, bool), later: (Flag, bool)) {
        let (first, second) = (self.handle(0), self.handle(1));
        // The budget of this task is whole again: nothing below is put off.
        tokio::task::yield_now().await;
        for _ in 0..COMMAND_QUEUE_CAPACITY {
            // A press of neither flag: it takes its place and changes nothing.
            is_begun(&mut Box::pin(first.press_flags(None, None))).await;
        }
        let mut overtaken = Box::pin(older.0.press(&first, older.1));
        is_begun(&mut overtaken).await;

        let taken = soon(later.0.press(&second, later.1)).await;
        assert_eq!(soon(taken.expect("taken").answered()).await, Ok(()));
        let taken = soon(overtaken).await.expect("taken");
        assert_eq!(soon(taken.answered()).await, Ok(()));
    }
}

/// Makes the first step of a press, and no other.
async fn is_begun<T>(press: &mut (impl Future<Output = T> + Unpin)) {
    let step = poll_fn(|context| Poll::Ready(core::pin::Pin::new(&mut *press).poll(context)));
    assert!(step.await.is_pending());
}

#[tokio::test]
async fn the_later_of_two_presses_counts_whichever_session_is_late() {
    let two = Two::in_the_lobby(180).await;
    for flag in [Flag::Mute, Flag::Deafen] {
        // From the opposite, and from what it is already.
        for on in [true, true, false, false] {
            two.press_out_of_order((flag, !on), (flag, on)).await;
            assert_eq!(two.flags(), flag.alone(on), "{flag:?} {on}");
            assert_eq!(two.flags_of(0), flag.alone(on), "{flag:?} {on}");
            // The server of the room the user is in, on the late session.
            let (muted, deafened) = flag.alone(on);
            two.sites[0].hears_that(muted, deafened).await;
        }
    }
}

#[tokio::test]
async fn a_press_of_the_other_flag_takes_nothing_back() {
    let two = Two::in_the_lobby(184).await;
    for on in [true, false] {
        two.press_out_of_order((Flag::Mute, on), (Flag::Deafen, on))
            .await;
        assert_eq!(two.flags(), (on, on));
        two.sites[0].hears_that(on, on).await;
    }
}

/// The session is reconnecting when it comes to its press.
#[tokio::test]
async fn the_later_press_counts_on_a_session_without_a_connection_too() {
    let two = Two::in_the_lobby(188).await;
    two.sites[0].away(true).await;
    two.sites[0].close().await;
    let mut reader = two.client.reader(two.session(0));
    support::wait_for(&mut reader, |state| !state.connection.is_connected()).await;

    two.press_out_of_order((Flag::Mute, false), (Flag::Mute, true))
        .await;
    assert_eq!(two.flags(), (true, false));
    assert_eq!(two.flags_of(0), (true, false));

    two.sites[0].away(false).await;
    two.are_connected().await;
    two.sites[0].asked_to_join(2).await;
    assert_eq!(two.sites[0].joined_with(), (true, false));
}

/// The server refuses a mute, and the user pressed mute on the other session
/// since. The value never changes in between, so the refusal cannot be told
/// from one of the last press by it.
#[tokio::test]
async fn a_refusal_takes_back_no_later_press_of_another_session() {
    for (seed, flag) in [(192, Flag::Mute), (196, Flag::Deafen)] {
        let two = Two::in_the_lobby(seed).await;
        two.sites[0].tell(Told::Nothing);
        let refused = soon(flag.press(&two.handle(0), true)).await;
        let later = soon(flag.press(&two.handle(1), true)).await;
        assert_eq!(soon(later.expect("taken").answered()).await, Ok(()));

        two.sites[0].tell(Told::Refuse);
        let refused = soon(refused.expect("taken").answered()).await;
        assert!(
            matches!(refused, Err(RequestError::PermissionDenied { .. })),
            "{refused:?}"
        );
        assert_eq!(two.flags(), flag.alone(true), "{flag:?}");
        assert_eq!(two.flags_of(0), flag.alone(true), "{flag:?}");
    }
}

/// A caller may set the flags with a request of its own. It is a press of the
/// moment the session got it, whenever the server answers.
#[tokio::test]
async fn a_request_that_is_answered_late_takes_back_no_later_press() {
    let two = Two::in_the_lobby(200).await;
    let first = two.handle(0);
    two.sites[0].tell(Told::Nothing);
    let unmute = v2::SetVoiceState {
        self_muted: Some(false),
        self_deafened: None,
    };
    let mut asked = Box::pin(first.request(unmute));
    is_begun(&mut asked).await;
    // The session takes one after the other: it has the request by now.
    soon(first.press_flags(None, None)).await.expect("taken");
    let later = soon(Flag::Mute.press(&two.handle(1), true)).await;
    assert_eq!(soon(later.expect("taken").answered()).await, Ok(()));

    two.sites[0].tell(Told::Everything);
    soon(asked).await.expect("carried out");
    assert_eq!(two.flags(), (true, false));
    two.sites[0].hears_that(true, false).await;
}
