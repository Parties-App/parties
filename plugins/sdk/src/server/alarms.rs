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
pub(super) struct Alarms<A>(BTreeMap<A, u64>);

impl<A: Ord + Clone> Alarms<A> {
    pub(super) fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub(super) fn set(&mut self, alarm: A, at_ms: u64) -> Result<(), TooManyAlarms> {
        if self.0.len() >= MAX_ALARMS && !self.0.contains_key(&alarm) {
            return Err(TooManyAlarms);
        }
        self.0.insert(alarm, at_ms);
        Ok(())
    }

    pub(super) fn forget(&mut self, alarm: &A) -> bool {
        self.0.remove(alarm).is_some()
    }

    /// When the next one is.
    pub(super) fn next_at(&self) -> Option<u64> {
        self.0.values().min().copied()
    }

    /// Takes out the earliest whose time has come; of several at one time the
    /// least.
    pub(super) fn take_due(&mut self, now_ms: u64) -> Option<A> {
        let due = self.0.iter().filter(|(_, at)| **at <= now_ms);
        let (alarm, _) = due.min_by_key(|(_, at)| **at)?;
        let alarm = alarm.clone();
        self.0.remove(&alarm);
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
        assert_eq!(alarms.take_due(9), None);
        assert_eq!(alarms.take_due(25), Some("also early"));
        assert_eq!(alarms.take_due(25), Some("early"));
        assert_eq!(alarms.take_due(25), Some("moved"));
        assert_eq!(alarms.take_due(25), None);
        assert!(alarms.forget(&"late"));
        assert!(!alarms.forget(&"late"));
        assert_eq!(alarms.next_at(), None);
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
