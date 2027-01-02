//! How the blinds grow.
//!
//! The time they are played is counted while a hand runs or is about to start.
//! It stands still while nobody can play. When it is over, the next hand has
//! the next blinds: one step a hand, however long the last one took, and what
//! was played beyond counts for the step after it.

use parties_plugin::text::timed;

use super::{PAUSE_MS, Table};
use crate::settings::LAST_LEVEL;
use crate::talk::{Blinds, Growth};

/// Where the blinds are.
struct Step {
    level: u32,
    /// How much of [`Session::level_ms`](crate::session::Session) belongs to
    /// the steps before this one.
    passed_ms: u64,
}

impl Table {
    /// Before a hand is dealt whose time has come.
    pub(super) fn grow_blinds(&mut self) {
        let Step { level, passed_ms } = self.next_step();
        let session = &mut self.session;
        session.level = level;
        session.level_ms = session.level_ms.saturating_sub(passed_ms);
    }

    /// Those of the hand that runs, or else of the next one.
    pub(super) fn blinds(&self) -> Blinds {
        let playing = self.playing.as_ref().filter(|_| self.hand_runs());
        playing.map_or_else(
            || self.settings.blinds(self.next_step().level),
            |playing| playing.blinds,
        )
    }

    /// When those grow that [`Self::blinds`] gives.
    pub(super) fn growth(&self) -> Option<Growth> {
        let growth_ms = self.settings.growth_ms?;
        let Step { level, passed_ms } = if self.hand_runs() {
            let level = self.session.level;
            Step {
                level,
                passed_ms: 0,
            }
        } else {
            self.next_step()
        };
        if level >= LAST_LEVEL {
            return None;
        }
        let start = (self.clock.at + passed_ms).saturating_sub(self.session.level_ms);
        Some(Growth {
            to: self.settings.blinds(level + 1),
            time: self.clock.reckon(timed(start, start + growth_ms)),
        })
    }

    /// Where the next hand will be.
    fn next_step(&self) -> Step {
        let Some(growth_ms) = self.settings.growth_ms else {
            return Step {
                level: 0,
                passed_ms: self.session.level_ms,
            };
        };
        // Counted to the moment for which it was planned, also when it is dealt
        // a little later: pages were told its blinds by then.
        let start = self.next_hand.map(|time| time.end_ms);
        let start = start.unwrap_or(self.clock.at + PAUSE_MS);
        let played = (self.session.level_ms + start).saturating_sub(self.clock.at);
        let level = self.session.level;
        if played < growth_ms || level >= LAST_LEVEL {
            return Step {
                level,
                passed_ms: 0,
            };
        }
        Step {
            level: level + 1,
            passed_ms: played - played % growth_ms,
        }
    }
}
