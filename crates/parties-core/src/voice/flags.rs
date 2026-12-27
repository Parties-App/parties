//! The mute and deafen flags of the user, which are the same in every session.
//!
//! They are pressed on any session, and each session comes to its own presses
//! when it can. The last press counts all the same: every press has a number,
//! given where all sessions meet and in the order they were made, and a session
//! that comes to its press after a later one was taken changes nothing. The
//! room of the user follows the same rule ([`super::microphone`]).

use crate::engine::SessionId;

/// The number of a press of mute or deafen: a later press has a greater one,
/// on whichever session it was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PressNumber(u64);

/// What a press of mute and deafen replaced, to put it back when the server
/// refuses: for each flag it set, the value before and the value asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlagsUndo {
    pub(crate) muted: Option<(bool, bool)>,
    pub(crate) deafened: Option<(bool, bool)>,
}

/// One of the two flags, and the last press that set it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Flag {
    on: bool,
    press: PressNumber,
    pressed_on: Option<SessionId>,
}

impl Flag {
    /// Sets the flag, unless a later press did.
    fn set(
        &mut self,
        session: SessionId,
        press: PressNumber,
        wanted: Option<bool>,
    ) -> Option<(bool, bool)> {
        let wanted = wanted.filter(|_| press > self.press)?;
        let before = self.on;
        *self = Self {
            on: wanted,
            press,
            pressed_on: Some(session),
        };
        Some((before, wanted))
    }

    /// Puts back what a press on `session` replaced. The server of that
    /// session refuses a later press of the same there too; what was pressed
    /// on another session since is none of its business.
    fn put_back(&mut self, session: SessionId, undo: Option<(bool, bool)>) -> Option<bool> {
        let (before, wanted) = undo?;
        if self.pressed_on != Some(session) || self.on != wanted {
            return None;
        }
        self.on = before;
        Some(before)
    }
}

/// Both flags. A press of one says nothing about the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserFlags {
    last: PressNumber,
    muted: Flag,
    deafened: Flag,
}

impl UserFlags {
    pub(crate) const fn muted(&self) -> bool {
        self.muted.on
    }

    pub(crate) const fn deafened(&self) -> bool {
        self.deafened.on
    }

    /// The user pressed something: the number of the press.
    pub(crate) const fn pressed(&mut self) -> PressNumber {
        self.last = PressNumber(self.last.0 + 1);
        self.last
    }

    /// A session comes to a press. Returns what it changed: nothing of a flag
    /// that was set by a later press.
    pub(crate) fn set(
        &mut self,
        session: SessionId,
        press: PressNumber,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> FlagsUndo {
        FlagsUndo {
            muted: self.muted.set(session, press, muted),
            deafened: self.deafened.set(session, press, deafened),
        }
    }

    /// The server of a session refused a press. Returns the flags that are
    /// back to what they were, mute and deafen: not one that was changed since,
    /// or pressed on another session.
    pub(crate) fn put_back(
        &mut self,
        session: SessionId,
        undo: FlagsUndo,
    ) -> (Option<bool>, Option<bool>) {
        (
            self.muted.put_back(session, undo.muted),
            self.deafened.put_back(session, undo.deafened),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: SessionId = SessionId(1);
    const DAY: SessionId = SessionId(2);

    fn mute(
        flags: &mut UserFlags,
        session: SessionId,
        press: PressNumber,
        wanted: bool,
    ) -> FlagsUndo {
        flags.set(session, press, Some(wanted), None)
    }

    #[test]
    fn the_later_press_counts_in_whatever_order_the_sessions_come_to_them() {
        for wanted in [true, false] {
            let mut flags = UserFlags::default();
            let older = flags.pressed();
            let later = flags.pressed();
            mute(&mut flags, DAY, later, wanted);
            assert_eq!(
                mute(&mut flags, NIGHT, older, !wanted),
                FlagsUndo::default()
            );
            assert_eq!(flags.muted(), wanted);
        }
    }

    #[test]
    fn a_press_overtakes_the_flag_it_is_for_and_not_the_other() {
        let mut flags = UserFlags::default();
        let both = flags.pressed();
        let undeafen = flags.pressed();
        flags.set(DAY, undeafen, None, Some(false));
        let undo = flags.set(NIGHT, both, Some(true), Some(true));
        assert_eq!((undo.muted, undo.deafened), (Some((false, true)), None));
        assert_eq!((flags.muted(), flags.deafened()), (true, false));
    }

    #[test]
    fn a_refusal_puts_back_the_press_it_is_for() {
        let mut flags = UserFlags::default();
        let press = flags.pressed();
        let undo = mute(&mut flags, NIGHT, press, true);
        assert_eq!(flags.put_back(NIGHT, undo), (Some(false), None));
        assert!(!flags.muted());
    }

    #[test]
    fn a_refusal_leaves_a_later_press_of_another_session_alone() {
        let mut flags = UserFlags::default();
        let press = flags.pressed();
        let undo = mute(&mut flags, NIGHT, press, true);
        for wanted in [true, false, true] {
            let since = flags.pressed();
            mute(&mut flags, DAY, since, wanted);
            assert_eq!(flags.put_back(NIGHT, undo), (None, None));
            assert_eq!(flags.muted(), wanted);
        }
    }

    /// The window counts on it: `live_presses.rs` of parties-ui.
    #[test]
    fn a_refusal_also_lifts_the_same_pressed_again_on_its_session() {
        let mut flags = UserFlags::default();
        let presses = [true, false, true].map(|wanted| {
            let press = flags.pressed();
            mute(&mut flags, NIGHT, press, wanted)
        });
        assert_eq!(flags.put_back(NIGHT, presses[0]), (Some(false), None));
        assert!(!flags.muted());
    }
}
