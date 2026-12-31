//! The time of the party (`docs/architecture/21-plugins.md` section 6): the
//! clock of the server, as this client knows it.
//!
//! A server tells its time now and then. This clock puts half of the round
//! trip on top and goes on from there with the steady clock of the computer,
//! so that the clock on the wall may be wrong or be put right without anything
//! moving.

use core::time::Duration;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::time::Instant;

use crate::limits::{MAX_PARTY_TIME_MS, PARTY_TIMES_KEPT};

/// The clock of a party. A session has one for as long as it lives, and every
/// copy is the same clock.
///
/// What it shows never runs backwards. It stands still when the server turns
/// out to be behind it, until the server has caught up.
#[derive(Clone, Debug)]
pub struct PartyClock(Arc<Mutex<Told>>);

#[derive(Debug)]
struct Told {
    /// Where the steady clock is counted from.
    origin: Instant,
    /// The last times the server told.
    times: VecDeque<Time>,
    /// The latest time that was shown.
    shown: u64,
}

#[derive(Clone, Copy, Debug)]
struct Time {
    /// What the clock of the server said at the origin, in milliseconds, had
    /// this time not taken a moment to get here. It took some, so the clock
    /// was at least that far.
    at_least: i64,
    /// How long half a round trip was.
    half_trip: i64,
}

impl Default for PartyClock {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Told {
            origin: Instant::now(),
            times: VecDeque::new(),
            shown: 0,
        })))
    }
}

/// Two are equal when they are one and the same.
impl PartialEq for PartyClock {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl PartyClock {
    /// The time of the party in milliseconds since the Unix epoch. `None`
    /// until a server told one.
    #[must_use]
    pub fn now_ms(&self) -> Option<u64> {
        let now = Instant::now();
        let mut told = self.told();
        let at_origin = told.at_origin()?;
        let time = at_origin.saturating_add(told.since_origin(now));
        told.shown = told.shown.max(u64::try_from(time).unwrap_or(0));
        Some(told.shown)
    }

    /// The server told its time, over a connection with this round trip.
    pub(crate) fn heard(&self, time_ms: u64, round_trip: Duration) {
        if is_time(time_ms) {
            self.told().hear(time_ms, round_trip);
        }
    }

    /// The first time of a new connection. Whatever another one said does not
    /// count any more: the server may have begun anew, with another clock.
    pub(crate) fn begins(&self, time_ms: u64, round_trip: Duration) {
        if is_time(time_ms) {
            // Under one lock: whoever asks meanwhile is not told that there is
            // no time.
            let mut told = self.told();
            told.times.clear();
            told.hear(time_ms, round_trip);
        }
    }

    /// The values are plain numbers, good after a panic too.
    fn told(&self) -> MutexGuard<'_, Told> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Told {
    fn hear(&mut self, time_ms: u64, round_trip: Duration) {
        let time = i64::try_from(time_ms).unwrap_or(i64::MAX);
        let time = Time {
            at_least: time.saturating_sub(self.since_origin(Instant::now())),
            half_trip: whole_ms(round_trip / 2),
        };
        if self.times.len() >= PARTY_TIMES_KEPT {
            self.times.pop_front();
        }
        self.times.push_back(time);
    }

    /// What the clock of the server said at the origin. Of the times it told,
    /// the one that was held up least says most, and the shortest round trip
    /// was one without a queue.
    fn at_origin(&self) -> Option<i64> {
        let at_least = self.times.iter().map(|time| time.at_least).max()?;
        let half_trip = self.times.iter().map(|time| time.half_trip).min()?;
        Some(at_least.saturating_add(half_trip))
    }

    fn since_origin(&self, now: Instant) -> i64 {
        whole_ms(now.saturating_duration_since(self.origin))
    }
}

fn is_time(time_ms: u64) -> bool {
    (1..=MAX_PARTY_TIME_MS).contains(&time_ms)
}

fn whole_ms(time: Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests;
