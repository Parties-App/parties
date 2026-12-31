//! The commands a plugin has not answered yet
//! (docs/architecture/21-plugins.md, section 4.3). It takes the time as an
//! argument.

use std::collections::BTreeMap;
use std::time::Instant;

use crate::limits::{ANSWERING, MAX_OPEN_COMMANDS};
use crate::queues::Busy;
use crate::world::CommandId;

/// Each is here until it is answered or its time is up, and the server is told
/// of either once.
#[derive(Debug, Default)]
pub(crate) struct Commands {
    /// With the time each was given at.
    open: BTreeMap<CommandId, Instant>,
    /// The run is over.
    is_closed: bool,
}

impl Commands {
    /// Whether there is room for another command.
    pub(crate) fn check(&self, id: CommandId) -> Result<(), Busy> {
        let is_full = self.open.len() >= MAX_OPEN_COMMANDS;
        if self.is_closed || is_full || self.open.contains_key(&id) {
            return Err(Busy);
        }
        Ok(())
    }

    pub(crate) fn begin(&mut self, id: CommandId, now: Instant) {
        self.open.insert(id, now);
    }

    /// Whether an answer of now is the first one and in time.
    pub(crate) fn answer(&mut self, id: CommandId, now: Instant) -> bool {
        let is_open = self.open.get(&id).is_some_and(|at| now < *at + ANSWERING);
        if is_open {
            self.open.remove(&id);
        }
        is_open
    }

    /// When the time of the next one is up.
    pub(crate) fn next_at(&self) -> Option<Instant> {
        self.open.values().min().map(|at| *at + ANSWERING)
    }

    /// Those whose time is up. They cannot be answered any more.
    pub(crate) fn expired(&mut self, now: Instant) -> Vec<CommandId> {
        let expired = self.open.extract_if(.., |_, at| now >= *at + ANSWERING);
        expired.map(|(id, _)| id).collect()
    }

    /// Those that nobody will answer. No others are taken from now on.
    pub(crate) fn close(&mut self) -> Vec<CommandId> {
        self.is_closed = true;
        std::mem::take(&mut self.open).into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_command_is_answered_once_and_in_ten_seconds() {
        let start = Instant::now();
        let mut commands = Commands::default();
        for (id, after) in [(1, 0), (2, 1), (3, 2)] {
            commands.begin(id, start + Duration::from_secs(after));
        }
        assert_eq!(commands.check(3), Err(Busy));
        let end = start + ANSWERING;
        let last = end - Duration::from_millis(1);
        assert_eq!(commands.next_at(), Some(end));
        assert!(!commands.answer(9, last));
        assert!(commands.answer(1, last));
        assert!(!commands.answer(1, last));
        assert_eq!(commands.expired(end), [0_u64; 0]);
        // Too late, though nobody was told of it yet.
        let end = end + Duration::from_secs(1);
        assert!(!commands.answer(2, end));
        assert_eq!(commands.expired(end), [2]);
        assert_eq!(commands.expired(end), [0_u64; 0]);
        assert_eq!(commands.close(), [3]);
        assert_eq!(commands.check(4), Err(Busy));
    }

    #[test]
    fn only_so_many_wait_for_an_answer() {
        let now = Instant::now();
        let mut commands = Commands::default();
        for id in 0..MAX_OPEN_COMMANDS as u64 {
            assert_eq!(commands.check(id), Ok(()));
            commands.begin(id, now);
        }
        assert_eq!(commands.check(u64::MAX), Err(Busy));
        assert!(commands.answer(0, now));
        assert_eq!(commands.check(u64::MAX), Ok(()));
    }
}
