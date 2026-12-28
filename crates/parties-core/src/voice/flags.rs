//! The mute and deafen flags of the user, which are the same in every session.
//!
//! They are pressed on any session, and each session comes to its own presses
//! when it can. The last press counts all the same: every press has a number,
//! given where all sessions meet and in the order they were made. The room of
//! the user follows the same rule ([`super::microphone`]).
//!
//! To close the microphone, or to hear nobody, needs nobody's leave: a press
//! that turns a flag on stands from the moment it is made, whatever any server
//! says of it. One that turns a flag off holds from the moment its session
//! comes to it, and its server may still refuse it. So a flag is two things:
//! what it was settled to, and the presses since that turn it off and are not
//! answered. While there is one of those it is off. One that is refused goes,
//! and the flag is what is left.

use crate::engine::SessionId;

/// The number of a press of mute or deafen: a later press has a greater one,
/// on whichever session it was made. The least one is that of no press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PressNumber(u64);

/// One of the two flags.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Flag {
    /// The last press nobody can refuse any more, and what it set.
    settled: (PressNumber, bool),
    /// The presses after that one, the last one last, each with its session.
    /// All turn the flag off. Each is a request its session waits for, and the
    /// number of those has a bound
    /// ([`MAX_IN_FLIGHT_REQUESTS`](crate::limits::MAX_IN_FLIGHT_REQUESTS) and
    /// [`VOICE_REQUEST_RESERVE`](crate::limits::VOICE_REQUEST_RESERVE)).
    unanswered: Vec<(PressNumber, SessionId)>,
}

impl Flag {
    fn is_on(&self) -> bool {
        self.settled.1 && self.unanswered.is_empty()
    }

    /// A session comes to a press. Returns whether it turns the flag off and
    /// is the last one, so that the server is to be asked.
    fn take(&mut self, session: SessionId, number: PressNumber, on: bool) -> bool {
        let last = self.unanswered.last().map_or(self.settled.0, |last| last.0);
        let is_asked = !on && number > last;
        if is_asked {
            self.unanswered.push((number, session));
        } else {
            // Of an older one: what is left when the later ones are refused.
            self.settle_to(number, on);
        }
        is_asked
    }

    /// The press stands for good, and none before it matters any more.
    fn settle(&mut self, number: PressNumber) {
        if self.unanswered.iter().any(|press| press.0 == number) {
            self.settle_to(number, false);
        }
    }

    fn settle_to(&mut self, number: PressNumber, on: bool) {
        if number > self.settled.0 {
            self.settled = (number, on);
            self.unanswered.retain(|press| press.0 > number);
        }
    }

    /// The server refused the press, or never took it. That says nothing of
    /// any other.
    fn take_back(&mut self, number: PressNumber) {
        self.unanswered.retain(|press| press.0 != number);
    }

    /// The last of the presses of a session, which stands with those before
    /// it: nobody answers them any more.
    fn settle_all_of(&mut self, session: SessionId) {
        let last = self.unanswered.iter().rfind(|press| press.1 == session);
        if let Some((number, _)) = last.copied() {
            self.settle_to(number, false);
        }
    }
}

/// Both flags. A press of one says nothing about the other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserFlags {
    last: PressNumber,
    muted: Flag,
    deafened: Flag,
}

impl UserFlags {
    pub(crate) fn muted(&self) -> bool {
        self.muted.is_on()
    }

    pub(crate) fn deafened(&self) -> bool {
        self.deafened.is_on()
    }

    /// The number of the last press that was made, taken by its session or not.
    pub(crate) const fn last_press(&self) -> PressNumber {
        self.last
    }

    /// The user pressed something: the number of the press. What it turns on
    /// is on from here, and what it turns off is for its session to take.
    pub(crate) fn pressed(&mut self, muted: Option<bool>, deafened: Option<bool>) -> PressNumber {
        self.last = PressNumber(self.last.0 + 1);
        for (flag, set) in [(&mut self.muted, muted), (&mut self.deafened, deafened)] {
            if set == Some(true) {
                flag.settle_to(self.last, true);
            }
        }
        self.last
    }

    /// A session comes to a press. Returns whether the press turns a flag off
    /// that no later one has set, so that the server is to be asked.
    pub(crate) fn take(
        &mut self,
        session: SessionId,
        number: PressNumber,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> bool {
        let unmutes = muted.is_some_and(|on| self.muted.take(session, number, on));
        let undeafens = deafened.is_some_and(|on| self.deafened.take(session, number, on));
        unmutes || undeafens
    }

    /// The server carried a press out, or is not asked or will never answer.
    pub(crate) fn settle(&mut self, number: PressNumber) {
        self.muted.settle(number);
        self.deafened.settle(number);
    }

    /// The connection of a session is over: its presses stand.
    pub(crate) fn settle_all_of(&mut self, session: SessionId) {
        self.muted.settle_all_of(session);
        self.deafened.settle_all_of(session);
    }

    /// The server refused a press, or it could not be sent in time.
    pub(crate) fn take_back(&mut self, number: PressNumber) {
        self.muted.take_back(number);
        self.deafened.take_back(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: SessionId = SessionId(1);
    const DAY: SessionId = SessionId(2);

    /// Presses of mute, made one after the other, each taken by its session
    /// before the next.
    fn pressed(presses: &[(SessionId, bool)]) -> (UserFlags, Vec<PressNumber>) {
        let mut flags = UserFlags::default();
        let press = |(session, on): &(SessionId, bool)| {
            let number = flags.pressed(Some(*on), None);
            let is_asked = flags.take(*session, number, Some(*on), None);
            assert_eq!(is_asked, !on, "only the end of a mute is asked for");
            number
        };
        let numbers = presses.iter().map(press).collect();
        (flags, numbers)
    }

    #[test]
    fn what_is_turned_on_is_on_before_a_session_comes_to_it() {
        let mut flags = UserFlags::default();
        flags.pressed(Some(true), None);
        assert_eq!((flags.muted(), flags.deafened()), (true, false));
        let off = flags.pressed(Some(false), Some(true));
        assert_eq!((flags.muted(), flags.deafened()), (true, true));
        assert!(flags.take(NIGHT, off, Some(false), Some(true)));
        assert_eq!((flags.muted(), flags.deafened()), (false, true));
    }

    /// Whatever becomes of it, and of the ones before and after it.
    #[test]
    fn nothing_takes_a_mute_back() {
        let on_one = [(NIGHT, true), (NIGHT, false), (NIGHT, true)];
        let on_two = [(NIGHT, true), (DAY, false), (NIGHT, true)];
        for presses in [on_one, on_two] {
            let (mut flags, press) = pressed(&presses);
            for number in press {
                flags.take_back(number);
                assert!(flags.muted());
            }
        }
    }

    #[test]
    fn the_later_press_counts_in_whatever_order_the_sessions_come_to_them() {
        for on in [true, false] {
            let mut flags = UserFlags::default();
            let older = flags.pressed(Some(!on), None);
            let later = flags.pressed(Some(on), None);
            assert_eq!(flags.take(DAY, later, Some(on), None), !on);
            assert!(!flags.take(NIGHT, older, Some(!on), None));
            assert_eq!(flags.muted(), on);
            flags.settle(later);
            assert!(!flags.take(NIGHT, older, Some(!on), None));
            assert_eq!(flags.muted(), on);
        }
    }

    #[test]
    fn a_press_overtakes_the_flag_it_is_for_and_not_the_other() {
        let mut flags = UserFlags::default();
        let both = flags.pressed(Some(true), Some(true));
        let undeafen = flags.pressed(None, Some(false));
        assert!(flags.take(DAY, undeafen, None, Some(false)));
        assert!(!flags.take(NIGHT, both, Some(true), Some(true)));
        assert_eq!((flags.muted(), flags.deafened()), (true, false));
    }

    /// Whether the session comes to the mute before the refusal or after it.
    #[test]
    fn a_refused_press_leaves_the_mute_before_it() {
        for comes_after in [true, false] {
            let mut flags = UserFlags::default();
            let mute = flags.pressed(Some(true), None);
            let unmute = flags.pressed(Some(false), None);
            flags.take(DAY, unmute, Some(false), None);
            assert!(!flags.muted());
            if comes_after {
                flags.take_back(unmute);
            }
            flags.take(NIGHT, mute, Some(true), None);
            flags.take_back(unmute);
            assert!(flags.muted());
        }
    }

    /// Of two that end a mute one is enough, and in whatever order the
    /// refusals of both come, the mute from before them is back.
    #[test]
    fn a_refusal_takes_back_the_one_press_it_is_for() {
        for session in [NIGHT, DAY] {
            for (first, second) in [(1, 2), (2, 1)] {
                let presses = [(NIGHT, true), (NIGHT, false), (session, false)];
                let (mut flags, press) = pressed(&presses);
                flags.take_back(press[first]);
                assert!(!flags.muted(), "the other one stands");
                flags.take_back(press[second]);
                assert!(flags.muted());
            }
        }
    }

    #[test]
    fn a_press_that_was_carried_out_is_not_taken_back() {
        let (mut flags, press) = pressed(&[(NIGHT, true), (NIGHT, false), (DAY, false)]);
        flags.settle(press[1]);
        flags.take_back(press[1]);
        flags.take_back(press[2]);
        assert!(!flags.muted());
    }

    #[test]
    fn what_a_lost_connection_leaves_unanswered_stands() {
        let (mut flags, press) = pressed(&[(DAY, true), (DAY, false), (NIGHT, false)]);
        flags.settle_all_of(NIGHT);
        assert!(flags.muted.unanswered.is_empty());
        for number in press {
            flags.take_back(number);
        }
        assert!(!flags.muted());
    }
}
