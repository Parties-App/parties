//! How the blinds grow.
//!
//! The time they are played is counted while a hand runs or is about to start.
//! It stands still while nobody can play. When it is over, the next hand has
//! the next blinds: one step a hand, however long the last one took, and what
//! was played beyond counts for the step after it.

use parties_plugin::text::timed;

use super::Table;
use crate::settings::LAST_LEVEL;
use crate::talk::{Blinds, Growth};

impl Table {
    /// Counts the time up to now, if it runs.
    pub(super) fn count_time(&mut self, now: u64) {
        if let Some(from) = self.counted_to {
            self.session.level_ms += now.saturating_sub(from);
            self.counted_to = Some(now);
        }
    }

    /// Before a hand is dealt.
    pub(super) fn grow_blinds(&mut self) {
        let Some(growth_ms) = self.settings.growth_ms else {
            self.session.level = 0;
            self.session.level_ms = 0;
            return;
        };
        if self.session.level_ms >= growth_ms && self.session.level < LAST_LEVEL {
            self.session.level += 1;
            self.session.level_ms %= growth_ms;
        }
    }

    /// Those of the hand that runs, or else of the next one.
    pub(super) fn blinds(&self) -> Blinds {
        let playing = self.playing.as_ref().filter(|_| self.hand_runs());
        playing.map_or_else(
            || self.settings.blinds(self.level()),
            |playing| playing.blinds,
        )
    }

    pub(super) fn growth(&self, now: u64) -> Option<Growth> {
        let growth_ms = self.settings.growth_ms?;
        if self.session.level >= LAST_LEVEL {
            return None;
        }
        // When it was longer than that, it is over: the next hand has them.
        let played = self.session.level_ms.min(growth_ms);
        let start = now.saturating_sub(played);
        let time = timed(start, start + growth_ms);
        Some(Growth {
            to: self.settings.blinds(self.session.level + 1),
            time: match self.counted_to {
                Some(_) => time,
                None => time.paused_at(now),
            },
        })
    }

    /// Blinds that do not grow any more are those of the settings.
    fn level(&self) -> u32 {
        match self.settings.growth_ms {
            Some(_) => self.session.level,
            None => 0,
        }
    }
}
