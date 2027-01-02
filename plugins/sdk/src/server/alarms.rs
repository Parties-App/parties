//! When the plugin wants to be woken, and for what.

use std::collections::BTreeMap;
use std::fmt;

/// The most alarms at a time.
pub const MAX_ALARMS: usize = 4096;

/// There are [`MAX_ALARMS`] already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyAlarms;

impl fmt::Display for TooManyAlarms {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the plugin has {MAX_ALARMS} alarms already")
    }
}

impl std::error::Error for TooManyAlarms {}

/// Each with its time. There are few, and the first one is looked for.
pub(super) struct Alarms<A> {
    alarms: BTreeMap<A, Set>,
    /// How often one was set.
    sets: u64,
}

struct Set {
    at_ms: u64,
    /// How often one was set before.
    number: u64,
}

/// The alarms that are due at one moment. What is set later is not among them,
/// also when it is for now.
pub(super) struct Round {
    now_ms: u64,
    sets: u64,
}

impl Round {
    fn has(&self, set: &Set) -> bool {
        set.at_ms <= self.now_ms && set.number < self.sets
    }
}

impl<A: Ord + Clone> Alarms<A> {
    pub(super) fn new() -> Self {
        Self {
            alarms: BTreeMap::new(),
            sets: 0,
        }
    }

    pub(super) fn set(&mut self, alarm: A, at_ms: u64) -> Result<(), TooManyAlarms> {
        if self.alarms.len() >= MAX_ALARMS && !self.alarms.contains_key(&alarm) {
            return Err(TooManyAlarms);
        }
        let number = self.sets;
        self.alarms.insert(alarm, Set { at_ms, number });
        self.sets += 1;
        Ok(())
    }

    pub(super) fn forget(&mut self, alarm: &A) -> bool {
        self.alarms.remove(alarm).is_some()
    }

    /// When the next one is.
    pub(super) fn next_at(&self) -> Option<u64> {
        self.alarms.values().map(|set| set.at_ms).min()
    }

    /// Those whose time has come now.
    pub(super) fn round(&self, now_ms: u64) -> Round {
        let sets = self.sets;
        Round { now_ms, sets }
    }

    /// Whether one of this round has not been taken.
    pub(super) fn has(&self, round: &Round) -> bool {
        self.alarms.values().any(|set| round.has(set))
    }

    /// Takes out the earliest of this round; of several at one time the least.
    pub(super) fn take(&mut self, round: &Round) -> Option<A> {
        let due = self.alarms.iter().filter(|(_, set)| round.has(set));
        let (alarm, _) = due.min_by_key(|(_, set)| set.at_ms)?;
        let alarm = alarm.clone();
        self.alarms.remove(&alarm);
        Some(alarm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_come_in_the_order_of_their_times_and_each_once() {
        let mut alarms = Alarms::new();
        for (alarm, at) in [
            ("late", 30),
            ("moved", 1),
            ("early", 10),
            ("also early", 10),
        ] {
            alarms.set(alarm, at).expect("room");
        }
        alarms.set("moved", 20).expect("room");
        assert_eq!(alarms.next_at(), Some(10));
        assert_eq!(alarms.take(&alarms.round(9)), None);
        let round = alarms.round(25);
        assert_eq!(alarms.take(&round), Some("also early"));
        assert_eq!(alarms.take(&round), Some("early"));
        assert_eq!(alarms.take(&round), Some("moved"));
        assert_eq!(alarms.take(&round), None);
        assert!(alarms.forget(&"late"));
        assert!(!alarms.forget(&"late"));
        assert_eq!(alarms.next_at(), None);
    }

    /// Otherwise the first would come again and again, and the others never.
    #[test]
    fn what_is_set_anew_waits_for_the_next_round() {
        let mut alarms = Alarms::new();
        for alarm in ["first", "forgotten", "moved", "second"] {
            alarms.set(alarm, 10).expect("room");
        }
        let round = alarms.round(10);
        assert_eq!(alarms.take(&round), Some("first"));
        alarms.set("first", 0).expect("room");
        alarms.set("moved", 10).expect("room");
        assert!(alarms.forget(&"forgotten"));
        assert_eq!(alarms.take(&round), Some("second"));
        assert_eq!(alarms.take(&round), None);

        let round = alarms.round(10);
        assert_eq!(alarms.take(&round), Some("first"));
        assert_eq!(alarms.take(&round), Some("moved"));
        assert_eq!(alarms.take(&round), None);
    }

    #[test]
    fn there_are_only_so_many() {
        let mut alarms = Alarms::new();
        for alarm in 0..MAX_ALARMS {
            alarms.set(alarm, 0).expect("room");
        }
        assert_eq!(alarms.set(MAX_ALARMS, 0), Err(TooManyAlarms));
        assert_eq!(alarms.set(0, 5), Ok(()), "one that is there is moved");
    }
}
