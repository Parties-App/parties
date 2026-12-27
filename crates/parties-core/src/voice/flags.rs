//! The mute and deafen flags of the user, which are the same in every session.
//!
//! They are pressed on any session, and each session comes to its own presses
//! when it can. The last press counts all the same: every press has a number,
//! given where all sessions meet and in the order they were made. The room of
//! the user follows the same rule ([`super::microphone`]).
//!
//! A press holds from the moment its session comes to it, though the server of
//! that session may still refuse it. So a flag is two things: what it was
//! settled to, and the presses since that are not answered. The last of those
//! is what it is now. One that is refused goes, and the flag is what is left.

use crate::engine::SessionId;

/// The number of a press of mute or deafen: a later press has a greater one,
/// on whichever session it was made. The least one is that of no press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PressNumber(u64);

/// A press of one flag that a server may still refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unanswered {
    number: PressNumber,
    session: SessionId,
    on: bool,
}

/// One of the two flags.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Flag {
    /// The last press nobody can refuse any more, and what it set.
    settled: (PressNumber, bool),
    /// The presses after that one, the last one last. Each is a request its
    /// session waits for, and the number of those has a bound
    /// ([`MAX_IN_FLIGHT_REQUESTS`](crate::limits::MAX_IN_FLIGHT_REQUESTS) and
    /// [`VOICE_REQUEST_RESERVE`](crate::limits::VOICE_REQUEST_RESERVE)).
    unanswered: Vec<Unanswered>,
}

impl Flag {
    fn is_on(&self) -> bool {
        self.unanswered
            .last()
            .map_or(self.settled.1, |press| press.on)
    }

    /// A session comes to a press. Returns whether the flag is by it, and the
    /// server is to be asked; a later press leaves nothing to ask.
    fn press(&mut self, press: Unanswered) -> bool {
        let is_last = self
            .unanswered
            .last()
            .map_or(self.settled.0, |last| last.number)
            < press.number;
        if is_last {
            self.unanswered.push(press);
        } else {
            // What is left when the later ones are refused.
            self.settle_to(press.number, press.on);
        }
        is_last
    }

    /// The press stands for good, and none before it matters any more.
    fn settle(&mut self, number: PressNumber) {
        let press = self.unanswered.iter().find(|press| press.number == number);
        if let Some(on) = press.map(|press| press.on) {
            self.settle_to(number, on);
        }
    }

    fn settle_to(&mut self, number: PressNumber, on: bool) {
        if number > self.settled.0 {
            self.settled = (number, on);
            self.unanswered.retain(|press| press.number > number);
        }
    }

    /// The server never took the press. That says nothing of any other.
    fn give_up(&mut self, number: PressNumber) -> Option<Unanswered> {
        let mut presses = self.unanswered.iter();
        let index = presses.position(|press| press.number == number)?;
        Some(self.unanswered.remove(index))
    }

    /// The server refused the press. It refuses the same pressed again on its
    /// session just so, and that goes with it, unless another session had a
    /// press in between: then the flag is not that server's to take back.
    fn refuse(&mut self, number: PressNumber) {
        let Some(refused) = self.give_up(number) else {
            return;
        };
        let mut since = self.unanswered.iter().filter(|press| press.number > number);
        if since.all(|press| press.session == refused.session) {
            self.unanswered
                .retain(|press| press.number < number || press.on != refused.on);
        }
    }

    /// The last of the presses of a session, which stands with those before
    /// it: nobody answers them any more.
    fn settle_all_of(&mut self, session: SessionId) {
        let of_it = |press: &&Unanswered| press.session == session;
        if let Some(last) = self.unanswered.iter().rfind(of_it).copied() {
            self.settle_to(last.number, last.on);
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

    /// The user pressed something: the number of the press.
    pub(crate) const fn pressed(&mut self) -> PressNumber {
        self.last = PressNumber(self.last.0 + 1);
        self.last
    }

    /// A session comes to a press. Returns what of it no later press has
    /// overtaken: mute and deafen.
    pub(crate) fn press(
        &mut self,
        session: SessionId,
        number: PressNumber,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> (Option<bool>, Option<bool>) {
        let of = |on| Unanswered {
            number,
            session,
            on,
        };
        (
            muted.filter(|on| self.muted.press(of(*on))),
            deafened.filter(|on| self.deafened.press(of(*on))),
        )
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

    /// A press could not be sent in time.
    pub(crate) fn give_up(&mut self, number: PressNumber) {
        self.muted.give_up(number);
        self.deafened.give_up(number);
    }

    /// The server refused a press.
    pub(crate) fn refuse(&mut self, number: PressNumber) {
        self.muted.refuse(number);
        self.deafened.refuse(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: SessionId = SessionId(1);
    const DAY: SessionId = SessionId(2);

    /// Presses of mute, made one after the other and taken in that order.
    fn pressed(presses: &[(SessionId, bool)]) -> (UserFlags, Vec<PressNumber>) {
        let mut flags = UserFlags::default();
        let press = |(session, on): &(SessionId, bool)| {
            let number = flags.pressed();
            let taken = flags.press(*session, number, Some(*on), None);
            assert_eq!(taken, (Some(*on), None));
            number
        };
        let numbers = presses.iter().map(press).collect();
        (flags, numbers)
    }

    #[test]
    fn the_later_press_counts_in_whatever_order_the_sessions_come_to_them() {
        for on in [true, false] {
            let mut flags = UserFlags::default();
            let (older, later) = (flags.pressed(), flags.pressed());
            assert_eq!(flags.press(DAY, later, Some(on), None), (Some(on), None));
            assert_eq!(flags.press(NIGHT, older, Some(!on), None), (None, None));
            assert_eq!(flags.muted(), on);
            flags.settle(later);
            assert_eq!(flags.press(NIGHT, older, Some(!on), None), (None, None));
            assert_eq!(flags.muted(), on);
        }
    }

    #[test]
    fn a_press_overtakes_the_flag_it_is_for_and_not_the_other() {
        let mut flags = UserFlags::default();
        let (both, undeafen) = (flags.pressed(), flags.pressed());
        flags.press(DAY, undeafen, None, Some(false));
        let taken = flags.press(NIGHT, both, Some(true), Some(true));
        assert_eq!(taken, (Some(true), None));
        assert_eq!((flags.muted(), flags.deafened()), (true, false));
    }

    /// Whether the older press comes before the refusal or after it.
    #[test]
    fn a_refused_press_overtakes_nothing() {
        for comes_after in [true, false] {
            let mut flags = UserFlags::default();
            let (older, later) = (flags.pressed(), flags.pressed());
            flags.press(DAY, later, Some(true), None);
            if comes_after {
                flags.refuse(later);
                assert!(!flags.muted());
            }
            flags.press(NIGHT, older, Some(true), None);
            flags.refuse(later);
            assert!(flags.muted());
        }
    }

    #[test]
    fn a_refusal_stops_at_a_press_of_another_session() {
        for is_answered in [true, false] {
            let (mut flags, press) = pressed(&[(NIGHT, true), (DAY, true), (NIGHT, true)]);
            if is_answered {
                flags.settle(press[1]);
            }
            flags.refuse(press[0]);
            assert!(flags.muted());
            // The third falls back on the second.
            flags.refuse(press[2]);
            assert!(flags.muted());
            flags.refuse(press[1]);
            assert_eq!(flags.muted(), is_answered);
        }
    }

    /// In whatever order the refusals come, what is left is what was there
    /// before: none brings a refused one back.
    #[test]
    fn refusals_in_any_order_leave_what_was_settled() {
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for order in orders {
            for before in [true, false] {
                let on_two = [
                    (NIGHT, before),
                    (DAY, !before),
                    (NIGHT, before),
                    (DAY, !before),
                ];
                let (mut flags, press) = pressed(&on_two);
                flags.settle(press[0]);
                for index in order {
                    flags.refuse(press[index + 1]);
                }
                assert_eq!(flags.muted(), before, "{order:?}");
            }
        }
    }

    /// The window counts on it: `live_presses.rs` of parties-ui.
    #[test]
    fn a_refusal_also_lifts_the_same_pressed_again_on_its_session() {
        let (mut flags, press) = pressed(&[(NIGHT, true), (NIGHT, false), (NIGHT, true)]);
        flags.refuse(press[0]);
        assert!(!flags.muted());
        // The one between them stands, whatever is said of the last.
        flags.settle(press[1]);
        flags.settle(press[2]);
        assert!(!flags.muted());
    }

    /// The server was never asked, and may well take the later one.
    #[test]
    fn a_press_given_up_takes_no_later_one_with_it() {
        let (mut flags, press) = pressed(&[(NIGHT, true), (NIGHT, false), (NIGHT, true)]);
        flags.give_up(press[0]);
        assert!(flags.muted());
        flags.give_up(press[2]);
        assert!(!flags.muted());
    }

    #[test]
    fn what_a_lost_connection_leaves_unanswered_stands() {
        let (mut flags, press) = pressed(&[(DAY, false), (NIGHT, false), (NIGHT, true)]);
        flags.settle_all_of(NIGHT);
        assert!(flags.muted.unanswered.is_empty());
        for number in press {
            flags.refuse(number);
        }
        assert!(flags.muted());
    }
}
