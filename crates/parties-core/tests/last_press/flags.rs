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
pub enum Flag {
    Mute,
    Deafen,
}

impl Flag {
    pub async fn press(
        self,
        session: &SessionHandle,
        on: bool,
    ) -> Result<FlagsTaken, RequestError> {
        match self {
            Self::Mute => session.press_flags(Some(on), None).await,
            Self::Deafen => session.press_flags(None, Some(on)).await,
        }
    }

    /// Mute and deafen, when this one is `on` and the other is not.
    pub const fn alone(self, on: bool) -> (bool, bool) {
        match self {
            Self::Mute => (on, false),
            Self::Deafen => (false, on),
        }
    }
}

impl Two {
    pub fn handle(&self, site: usize) -> SessionHandle {
        let session = self.client.engine.session(self.session(site));
        session.expect("the session")
    }

    /// The user's mute and deafen.
    pub fn flags(&self) -> (bool, bool) {
        let engine = self.client.engine.state().engine();
        (engine.muted, engine.deafened)
    }

    /// The flags as a session has them.
    pub fn flags_of(&self, site: usize) -> (bool, bool) {
        let voice = &self.client.state(self.session(site)).voice;
        (voice.muted, voice.deafened)
    }

    pub async fn in_the_lobby(seed: u8) -> Self {
        let two = Self::start(seed).await;
        let joined = two.press(Press::Room(0)).await;
        assert_eq!(soon(joined).await.expect("runs"), Ok(()));
        two
    }

    /// The same with a client that waits only so long for any answer.
    async fn in_the_lobby_with(seed: u8, patience: Duration) -> Self {
        let two = Self::with(seed, super::wishes::impatient(seed, patience)).await;
        two.let_into_the_lobby().await
    }

    /// An impatient client on a busy machine may give up on the way into the
    /// room, so that is pressed until the server has let the user in.
    pub async fn let_into_the_lobby(self) -> Self {
        for _ in 0..TRIES {
            let joined = self.press(Press::Room(0)).await;
            if soon(joined).await.expect("runs").is_ok() {
                return self;
            }
        }
        panic!("the server did not let the user in");
    }

    /// Presses `older` on the first session and `later` on the second, which
    /// comes to its press, and has the answer of its server, before the first
    /// comes to the other. Returns that answer.
    async fn press_out_of_order(&self, older: (Flag, bool), later: (Flag, bool)) -> Answer {
        let (first, second) = (self.handle(0), self.handle(1));
        fill_the_queue_of(&first).await;
        let mut overtaken = Box::pin(older.0.press(&first, older.1));
        is_begun(&mut overtaken).await;

        let taken = soon(later.0.press(&second, later.1)).await;
        let answer = soon(taken.expect("taken").answered()).await;
        let taken = soon(overtaken).await.expect("taken");
        assert_eq!(soon(taken.answered()).await, Ok(()));
        answer
    }

    /// The user is muted, and the server of the first session has heard so.
    async fn is_muted_at_first(&self) {
        let mute = self.press_flag(0, Flag::Mute, true).await;
        assert_eq!(soon(mute.answered()).await, Ok(()));
        self.sites[0].hears_that(true, false).await;
    }

    /// Presses, and returns once the session has taken it.
    pub async fn press_flag(&self, site: usize, flag: Flag, on: bool) -> FlagsTaken {
        let taken = soon(flag.press(&self.handle(site), on)).await;
        taken.expect("taken")
    }
}

/// The session comes to nothing that is pressed next before this task waits.
pub async fn fill_the_queue_of(session: &SessionHandle) {
    // The budget of this task is whole again: nothing below is put off.
    tokio::task::yield_now().await;
    for _ in 0..COMMAND_QUEUE_CAPACITY {
        // A press of neither flag: it takes its place and changes nothing.
        is_begun(&mut Box::pin(session.press_flags(None, None))).await;
    }
}

/// Makes the first step of a press, and no other.
pub async fn is_begun<T>(press: &mut (impl Future<Output = T> + Unpin)) {
    assert!(still_waits(press).await);
}

async fn still_waits<T>(answer: &mut (impl Future<Output = T> + Unpin)) -> bool {
    poll_fn(|context| {
        let step = core::pin::Pin::new(&mut *answer).poll(context);
        Poll::Ready(step.is_pending())
    })
    .await
}

#[tokio::test]
async fn the_later_of_two_presses_counts_whichever_session_is_late() {
    let two = Two::in_the_lobby(180).await;
    for flag in [Flag::Mute, Flag::Deafen] {
        // From the opposite, and from what it is already.
        for on in [true, true, false, false] {
            let later = two.press_out_of_order((flag, !on), (flag, on)).await;
            assert_eq!(later, Ok(()));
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
        let later = two.press_out_of_order((Flag::Mute, on), (Flag::Deafen, on));
        assert_eq!(later.await, Ok(()));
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

    let later = two.press_out_of_order((Flag::Mute, false), (Flag::Mute, true));
    assert_eq!(later.await, Ok(()));
    assert_eq!(two.flags(), (true, false));
    assert_eq!(two.flags_of(0), (true, false));

    two.sites[0].away(false).await;
    two.are_connected().await;
    two.sites[0].asked_to_join(2).await;
    assert_eq!(two.sites[0].joined_with(), (true, false));
}

/// How often a test begins anew whose case a stalling machine kept away.
const TRIES: usize = 5;

/// How long a press is waited for that meets the rate of the server. The pauses
/// of a session double from 100 ms, so it sends at 1500 ms and next at 3100: a
/// press made at first is given up in between, and one made shortly before that
/// has time left.
const OF_THE_RATE: Duration = Duration::from_millis(2_300);

/// How long an answer is waited for that does not come.
const OF_AN_ANSWER: Duration = Duration::from_secs(1);

pub fn is_refused(answer: &Answer) -> bool {
    matches!(answer, Err(RequestError::PermissionDenied { .. }))
}

/// The server refuses a press, and the user pressed the same on the other
/// session since. The value never changes in between, so the refusal cannot be
/// told from one of the last press by it. The server has the flag from before,
/// and hears of the one that stands. Of a mute nobody hears that it was
/// refused, for it stands either way.
#[tokio::test]
async fn a_refusal_takes_back_no_later_press_of_another_session() {
    for (seed, flag) in [(192, Flag::Mute), (196, Flag::Deafen)] {
        let two = Two::in_the_lobby(seed).await;
        for (on, times) in [(true, 2), (false, 4)] {
            two.sites[0].tell(Told::Nothing);
            let refused = two.press_flag(0, flag, on).await;
            two.sites[0].is_told_flags(times - 1).await;
            let later = two.press_flag(1, flag, on).await;
            assert_eq!(soon(later.answered()).await, Ok(()));

            two.sites[0].tell(Told::RefuseHeld);
            assert_eq!(is_refused(&soon(refused.answered()).await), !on);
            assert_eq!(two.flags(), flag.alone(on), "{flag:?}");
            assert_eq!(two.flags_of(0), flag.alone(on), "{flag:?}");
            two.sites[0].is_told_flags(times).await;
            let (muted, deafened) = flag.alone(on);
            two.sites[0].hears_that(muted, deafened).await;
        }
    }
}

/// A server that goes on refusing is told once more, and not for ever.
#[tokio::test]
async fn a_server_that_refuses_twice_is_not_asked_again() {
    let two = Two::in_the_lobby(204).await;
    two.sites[0].tell(Told::Nothing);
    let refused = two.press_flag(0, Flag::Mute, true).await;
    let later = two.press_flag(1, Flag::Mute, true).await;
    assert_eq!(soon(later.answered()).await, Ok(()));
    two.sites[0].tell(Told::Refuse);
    assert_eq!(soon(refused.answered()).await, Ok(()));
    two.sites[0].is_told_flags(2).await;
    tokio::time::sleep(LASTS).await;
    assert_eq!(two.sites[0].flag_changes(), 2);
    assert_eq!(two.flags(), (true, false));
}

/// The same for a press that is given up for the rate of the server, which is
/// told as soon as it takes one again.
#[tokio::test]
async fn a_press_given_up_for_its_rate_is_told_when_it_still_stands() {
    let _calm = CALM.read().await;
    let two = Two::in_the_lobby_with(208, OF_THE_RATE).await;
    two.is_muted_at_first().await;
    two.sites[0].tell(Told::FlagsWait);
    let given_up = two.press_flag(0, Flag::Mute, false).await;
    let later = two.press_flag(1, Flag::Mute, false).await;
    assert_eq!(soon(later.answered()).await, Ok(()));
    let answer = soon(given_up.answered()).await;
    assert!(
        matches!(answer, Err(RequestError::RateLimited { .. })),
        "{answer:?}"
    );
    assert_eq!(two.flags(), (false, false));
    two.sites[0].tell(Told::Everything);
    two.sites[0].hears_that(false, false).await;
}

/// Unmuted, muted and unmuted again, while the server takes no change for its
/// rate: the first is given up, and the last still waits its turn. On a machine
/// that stalls their times may be over together, which is another case: only a
/// try counts in which the last had no answer yet when the flags were read.
#[tokio::test]
async fn a_press_given_up_for_its_rate_takes_no_later_one_with_it() {
    let _calm = CALM.read().await;
    for _ in 0..TRIES {
        let two = Two::in_the_lobby_with(248, OF_THE_RATE).await;
        two.is_muted_at_first().await;
        two.sites[0].tell(Told::FlagsWait);
        let first = two.press_flag(0, Flag::Mute, false).await;
        tokio::time::sleep(OF_THE_RATE * 3 / 4).await;
        two.press_flag(0, Flag::Mute, true).await;
        let last = two.press_flag(0, Flag::Mute, false).await;
        let mut last = Box::pin(last.answered());
        let answer = soon(first.answered()).await;
        let flags = two.flags();
        let last_waits = still_waits(&mut last).await;
        if last_waits && matches!(answer, Err(RequestError::RateLimited { .. })) {
            assert_eq!(flags, (false, false));
            return;
        }
    }
    panic!("the first press was never given up before the last");
}

/// Nobody answers a mute and the press that takes it back, which waits for the
/// answer and never goes: the server carried out the first, and hears that it
/// is over.
#[tokio::test]
async fn a_press_that_was_never_sent_is_told_when_its_time_is_over() {
    let _calm = CALM.read().await;
    let two = Two::in_the_lobby_with(212, OF_AN_ANSWER).await;
    two.sites[0].tell(Told::Nothing);
    let mute = two.press_flag(0, Flag::Mute, true).await;
    let unmute = two.press_flag(0, Flag::Mute, false).await;
    assert_eq!(soon(mute.answered()).await, Ok(()));
    let answer = soon(unmute.answered()).await;
    assert_eq!(answer, Err(RequestError::TimedOut));
    assert_eq!(two.flags(), (false, false));
    two.sites[0].tell(Told::Everything);
    two.sites[0].is_told_flags(2).await;
    // The server had these flags before the mute too. It takes one change after
    // the other, so with the deafen it has carried out all before.
    two.press_flag(0, Flag::Deafen, true).await;
    two.sites[0].hears_that(false, true).await;
}

/// The later press ends a mute, and is refused before the session of the mute
/// comes to that one: it does not count any more, and the mute does.
#[tokio::test]
async fn a_refused_press_overtakes_nothing() {
    let two = Two::in_the_lobby(216).await;
    let there = two.press(Press::Room(1)).await;
    assert_eq!(soon(there).await.expect("runs"), Ok(()));
    assert!(two.ends_in(Press::Room(1).place()).await);
    two.sites[1].tell(Told::Refuse);
    let answer = two.press_out_of_order((Flag::Mute, true), (Flag::Mute, false));
    assert!(is_refused(&answer.await));
    assert_eq!(two.flags(), (true, false));
}

/// The first of three presses that end a mute is refused, and the second, of
/// the other session, stands: so does the third.
#[tokio::test]
async fn a_refusal_stops_at_a_press_of_another_session() {
    let two = Two::in_the_lobby(220).await;
    two.is_muted_at_first().await;
    two.sites[0].tell(Told::Nothing);
    let first = two.press_flag(0, Flag::Mute, false).await;
    two.sites[0].is_told_flags(2).await;
    let second = two.press_flag(1, Flag::Mute, false).await;
    let third = two.press_flag(0, Flag::Mute, false).await;
    two.sites[0].tell(Told::RefuseHeld);
    assert!(is_refused(&soon(first.answered()).await));
    assert_eq!(two.flags(), (false, false));
    for press in [second, third] {
        assert_eq!(soon(press.answered()).await, Ok(()));
    }
    assert_eq!(two.flags(), (false, false));
    two.sites[0].hears_that(false, false).await;
}

/// "Unmute" and "Mute" in a room, and then out of it before the first is
/// answered: the mute comes to a server that has no seat for the user, which
/// is no reason to put them on the air.
#[tokio::test]
async fn a_mute_that_arrives_after_the_user_left_stands() {
    for (seed, press) in [(224, Press::Leave(0)), (228, Press::Room(1))] {
        let two = Two::in_the_lobby(seed).await;
        two.sites[0].tell(Told::Nothing);
        let unmute = two.press_flag(0, Flag::Mute, false).await;
        two.sites[0].is_told_flags(1).await;
        let mute = two.press_flag(0, Flag::Mute, true).await;
        let left = two.press(press).await;
        two.sites[0].asked_to_leave(1).await;
        two.sites[0].tell(Told::Everything);
        assert_eq!(soon(left).await.expect("runs"), Ok(()));
        assert_eq!(soon(unmute.answered()).await, Ok(()));
        assert_eq!(soon(mute.answered()).await, Ok(()), "{press:?}");
        assert!(two.ends_in(press.place()).await, "{}", two.whereabouts());
        assert_eq!(two.flags(), (true, false), "{press:?}");
        assert_eq!(two.flags_of(1), (true, false), "{press:?}");
        if press.place().is_some() {
            two.sites[1].hears_that(true, false).await;
        }
    }
}

/// The server put the user out of the room, and its answer to a mute comes
/// before the session hears of that.
#[tokio::test]
async fn a_mute_that_finds_no_seat_stands() {
    let two = Two::in_the_lobby(244).await;
    two.sites[0].tell(Told::NoSeat);
    let mute = two.press_flag(0, Flag::Mute, true).await;
    assert_eq!(soon(mute.answered()).await, Ok(()));
    assert_eq!(two.flags(), (true, false));
}

/// A server refuses a mute of a user who is on the way to a room of the other:
/// they arrive there muted.
#[tokio::test]
async fn a_mute_refused_on_the_way_elsewhere_stands() {
    let two = Two::in_the_lobby(232).await;
    two.sites[0].tell(Told::Nothing);
    let mute = two.press_flag(0, Flag::Mute, true).await;
    two.sites[0].is_told_flags(1).await;
    two.sites[1].tell(Told::Nothing);
    let away = two.press(Press::Room(1)).await;
    two.sites[0].tell(Told::RefuseHeld);
    assert_eq!(soon(mute.answered()).await, Ok(()));
    assert_eq!(two.flags(), (true, false));
    // Where they still are.
    two.sites[0].hears_that(true, false).await;
    two.sites[1].tell(Told::Everything);
    assert_eq!(soon(away).await.expect("runs"), Ok(()));
    assert!(two.ends_in(Press::Room(1).place()).await);
    assert_eq!(two.sites[1].joined_with(), (true, false));
    assert_eq!(two.flags(), (true, false));
}

/// A caller may set the flags with a request of its own. It is a press of the
/// moment the caller made it, whenever the server answers.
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

/// Two presses on one session: a request of its own, and "Mute" after it. The
/// session gets both at once.
#[tokio::test]
async fn a_request_counts_from_when_it_is_made() {
    let two = Two::in_the_lobby(236).await;
    let handle = two.handle(0);
    let unmute = v2::SetVoiceState {
        self_muted: Some(false),
        self_deafened: None,
    };
    let (asked, muted) = tokio::join!(
        biased;
        soon(handle.request(unmute)),
        soon(handle.set_muted(true))
    );
    asked.expect("carried out");
    assert_eq!(muted, Ok(()));
    assert_eq!(two.flags(), (true, false));
    two.sites[0].hears_that(true, false).await;
}

/// The server carried out a request of a caller, and its answer is lost. The
/// caller hears that it failed, and the user is not muted: the server is told.
#[tokio::test]
async fn a_request_whose_answer_is_lost_does_not_leave_the_server_astray() {
    let _calm = CALM.read().await;
    let two = Two::in_the_lobby_with(240, OF_AN_ANSWER).await;
    two.sites[0].tell(Told::Unsaid);
    let mute = v2::SetVoiceState {
        self_muted: Some(true),
        self_deafened: None,
    };
    let asked = soon(two.handle(0).request(mute)).await;
    assert_eq!(asked, Err(RequestError::TimedOut));
    assert_eq!(two.flags(), (false, false));
    two.sites[0].is_told_flags(2).await;
    two.sites[0].hears_that(false, false).await;
}
