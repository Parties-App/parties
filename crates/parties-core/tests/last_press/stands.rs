//! To close one's own microphone, or to hear nobody, needs nobody's leave: a
//! press that does stands whatever the server answers. The end of it is taken
//! back when the server refuses it. The server is told of what it does not
//! have, and not for ever.

use super::flags::{Flag, fill_the_queue_of, is_begun, is_refused};
use super::*;

/// Longer than the client of these tests waits for any answer, and longer than
/// a voice datagram that was on its way takes to arrive.
const OVER: Duration = Duration::from_millis(700);

/// How long nothing of the user may come: a voice that is not muted sends every
/// 20 ms.
const SILENT_FOR: Duration = Duration::from_millis(300);

impl Two {
    /// A user in the lobby of the first server who talks all the time, and
    /// whose client waits so long for an answer.
    async fn talking_in_the_lobby(seed: u8, patience: Duration) -> Self {
        let two = Self::with(seed, seeded::talks(seed, patience)).await;
        let two = two.let_into_the_lobby().await;
        two.is_heard().await;
        two
    }

    /// Waits until the server hears the user from now on.
    async fn is_heard(&self) {
        let from = tokio::time::Instant::now();
        site::eventually("the voice", || {
            self.sites[0].sound_at().is_some_and(|at| at > from)
        })
        .await;
    }

    /// Nothing of the voice comes to the first server any more, and nobody
    /// says that it could.
    async fn stays_with(&self, flags: (bool, bool), why: &str) {
        tokio::time::sleep(OVER).await;
        let from = tokio::time::Instant::now();
        tokio::time::sleep(SILENT_FOR).await;
        let sound_at = self.sites[0].sound_at();
        assert!(sound_at.is_none_or(|at| at < from), "heard: {why}");
        assert_eq!(self.flags(), flags, "{why}");
        assert_eq!(self.flags_of(0), flags, "{why}");
    }
}

/// The server refuses it, puts it off for longer than the client waits, or
/// does not answer.
#[tokio::test]
async fn what_silences_the_user_stands_whatever_the_server_answers() {
    let _calm = CALM.read().await;
    for (seed, flag) in [(20, Flag::Mute), (24, Flag::Deafen)] {
        for told in [Told::Refuse, Told::FlagsWait, Told::Nothing] {
            let two = Two::talking_in_the_lobby(seed, seeded::SOON).await;
            let why = format!("{flag:?} {told:?}");
            two.sites[0].tell(told);
            let press = two.press_flag(0, flag, true).await;
            two.sites[0].is_told_flags(1).await;
            assert_eq!(soon(press.answered()).await, Ok(()), "{why}");
            two.stays_with(flag.alone(true), &why).await;
        }
    }
}

/// The connection ends before the answer: the next one begins with it.
#[tokio::test]
async fn a_mute_whose_answer_is_lost_with_the_connection_stands() {
    let two = Two::in_the_lobby(28).await;
    two.sites[0].tell(Told::Nothing);
    let mute = two.press_flag(0, Flag::Mute, true).await;
    two.sites[0].is_told_flags(1).await;
    two.sites[0].close().await;
    assert_eq!(soon(mute.answered()).await, Ok(()));
    two.sites[0].tell(Told::Everything);
    two.sites[0].asked_to_join(2).await;
    two.sites[0].hears_that(true, false).await;
    assert_eq!(two.sites[0].joined_with(), (true, false));
    assert_eq!(two.flags(), (true, false));
}

/// The queue of its session is full: nobody is heard until there is room.
#[tokio::test]
async fn a_mute_holds_before_its_session_comes_to_it() {
    let two = Two::in_the_lobby(32).await;
    for flag in [Flag::Mute, Flag::Deafen] {
        let before = two.flags();
        let first = two.handle(0);
        fill_the_queue_of(&first).await;
        let mut on = Box::pin(flag.press(&first, true));
        is_begun(&mut on).await;
        let (muted, deafened) = flag.alone(true);
        assert_eq!(two.flags(), (before.0 | muted, before.1 | deafened));
        assert_eq!(two.flags_of(0), before, "the session has not heard of it");
        soon(on).await.expect("taken");
        assert_eq!(two.flags_of(0), two.flags());
    }
    two.sites[0].hears_that(true, true).await;
}

#[tokio::test]
async fn what_opens_the_voice_again_is_taken_back_when_it_is_refused() {
    let _calm = CALM.read().await;
    for (seed, flag) in [(36, Flag::Mute), (40, Flag::Deafen)] {
        let two = Two::talking_in_the_lobby(seed, support::STEP).await;
        let (muted, deafened) = flag.alone(true);
        two.press_flag(0, flag, true).await;
        two.sites[0].hears_that(muted, deafened).await;
        let told = two.sites[0].flag_changes();

        two.sites[0].tell(Told::Nothing);
        let off = two.press_flag(0, flag, false).await;
        assert_eq!(two.flags(), (false, false), "at once");
        two.sites[0].is_told_flags(told + 1).await;
        two.sites[0].tell(Told::Refuse);
        assert!(is_refused(&soon(off.answered()).await));
        two.stays_with((muted, deafened), "taken back").await;
        assert_eq!(two.sites[0].flag_changes(), told + 1, "it has the flag");
    }
}

/// A server that goes on refusing is told at once and once more, and then
/// again after the next press. A room that is joined tells it by itself.
#[tokio::test]
async fn a_server_that_goes_on_refusing_is_told_when_something_happens() {
    let two = Two::in_the_lobby(44).await;
    two.sites[0].tell(Told::Refuse);
    for presses in 1..=3 {
        two.press_flag(0, Flag::Mute, true).await;
        two.sites[0].is_told_flags(2 * presses).await;
        tokio::time::sleep(LASTS).await;
        assert_eq!(two.sites[0].flag_changes(), 2 * presses);
        assert_eq!(two.flags(), (true, false));
    }
    // Neither does it hear more when it would listen again.
    two.sites[0].tell(Told::Everything);
    tokio::time::sleep(LASTS).await;
    assert_eq!(two.sites[0].flag_changes(), 6);
    let stage = two.press(Press::Stage(0)).await;
    assert_eq!(soon(stage).await.expect("runs"), Ok(()));
    assert_eq!(two.sites[0].joined_with(), (true, false));
    assert_eq!(two.sites[0].flag_changes(), 6, "the join said it");
}

/// The mute is on before the press arrives at its session, which is busy: the
/// session tells of it then, and not twice as often for the press itself.
#[tokio::test]
async fn a_mute_that_is_seen_before_it_arrives_is_told_no_oftener() {
    let two = Two::in_the_lobby(56).await;
    two.sites[0].tell(Told::Refuse);
    let first = two.handle(0);
    fill_the_queue_of(&first).await;
    soon(Flag::Mute.press(&first, true)).await.expect("taken");
    two.sites[0].is_told_flags(2).await;
    tokio::time::sleep(LASTS).await;
    assert_eq!(two.sites[0].flag_changes(), 2);
}

/// Muted, unmuted and muted again before the first answer. The unmute waits for
/// that, and says that the user is muted when it goes: so the server has the
/// flags of the engine, whatever it says to the rest.
#[tokio::test]
async fn a_change_that_waited_leaves_the_server_with_the_flags_of_the_user() {
    for (seed, then) in [(48, Told::CarryOutHeld), (52, Told::Refuse)] {
        let two = Two::in_the_lobby(seed).await;
        two.sites[0].tell(Told::Nothing);
        two.press_flag(0, Flag::Mute, true).await;
        two.sites[0].is_told_flags(1).await;
        let unmute = two.press_flag(0, Flag::Mute, false).await;
        let mute = two.press_flag(0, Flag::Mute, true).await;
        two.sites[0].tell(Told::CarryOutHeld);
        two.sites[0].is_told_flags(2).await;
        two.sites[0].hears_that(true, false).await;
        two.sites[0].tell(then);
        assert_eq!(soon(unmute.answered()).await, Ok(()), "{then:?}");
        two.sites[0].tell(Told::Refuse);
        assert_eq!(soon(mute.answered()).await, Ok(()), "{then:?}");
        tokio::time::sleep(LASTS).await;
        assert_eq!(two.flags(), (true, false), "{then:?}");
        assert_eq!(two.flags_of(0), (true, false), "{then:?}");
        // The server had them all along, and is told nothing it has.
        two.sites[0].hears_that(true, false).await;
        assert_eq!(two.sites[0].flag_changes(), 2, "{then:?}");

        // Unmuted on the other session: this one tells what is new to it.
        two.sites[0].tell(Told::Everything);
        two.press_flag(1, Flag::Mute, false).await;
        two.sites[0].hears_that(false, false).await;
    }
}
