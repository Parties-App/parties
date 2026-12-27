//! The presses of mute and deafen the engine has not heard of.
//!
//! A press is shown at once, and the engine hears of it when its effect has
//! run and the session has taken it. What the engine says of the flag until
//! then is from before the press: a window that showed it would take the next
//! press for the opposite of what the user means, and leave a user on the air
//! who believes that they are muted. So the last press is shown until all of
//! them have arrived. From then on the engine's word counts, whatever the
//! server answers.

use super::super::route::{Flag, FlagSet};

/// The presses of one flag that are on their way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OnTheWay {
    count: usize,
    /// What the last of them set.
    last: bool,
}

/// The presses that are on their way, of both flags. No more than the queue
/// and the places of the runner hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Presses {
    mute: OnTheWay,
    deafen: OnTheWay,
}

impl Presses {
    const fn of(&mut self, flag: Flag) -> &mut OnTheWay {
        match flag {
            Flag::Mute => &mut self.mute,
            Flag::Deafen => &mut self.deafen,
        }
    }

    /// A press was queued.
    pub(super) const fn queued(&mut self, press: FlagSet) {
        let presses = self.of(press.flag);
        presses.count += 1;
        presses.last = press.on;
    }

    /// A press has reached the engine, or never will. Whether it was the last
    /// of its flag.
    pub(super) const fn arrived(&mut self, flag: Flag) -> bool {
        let presses = self.of(flag);
        presses.count = presses.count.saturating_sub(1);
        presses.count == 0
    }

    /// What the window shows of a flag the engine has as `engine`.
    pub(super) const fn over(&self, engine: FlagSet) -> FlagSet {
        let presses = match engine.flag {
            Flag::Mute => self.mute,
            Flag::Deafen => self.deafen,
        };
        let on = if presses.count > 0 {
            presses.last
        } else {
            engine.on
        };
        FlagSet { on, ..engine }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn set(flag: Flag, on: bool) -> FlagSet {
        FlagSet { flag, on }
    }

    #[test]
    fn the_last_press_is_shown_until_all_have_arrived() {
        for flag in [Flag::Mute, Flag::Deafen] {
            for wanted in [true, false] {
                let engine = set(flag, !wanted);
                let mut presses = Presses::default();
                presses.queued(set(flag, wanted));
                assert_eq!(presses.over(engine), set(flag, wanted));
                presses.queued(set(flag, !wanted));
                presses.queued(set(flag, wanted));
                assert!(!presses.arrived(flag));
                assert!(!presses.arrived(flag));
                assert_eq!(presses.over(engine), set(flag, wanted));
                assert!(presses.arrived(flag));
                assert_eq!(presses.over(engine), engine, "the engine's word again");
            }
        }
    }

    #[test]
    fn a_press_of_one_flag_says_nothing_of_the_other() {
        let mut presses = Presses::default();
        presses.queued(set(Flag::Mute, true));
        for on in [true, false] {
            let deafen = set(Flag::Deafen, on);
            assert_eq!(presses.over(deafen), deafen);
        }
        assert!(presses.arrived(Flag::Mute));
    }
}
