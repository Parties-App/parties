//! The memory of a plugin: its linear memories, its tables and the pictures
//! it gave.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_plugin_api::limits::{MAX_PART_MEMORIES, MAX_PART_TABLES};
use wasmtime::ResourceLimiter;

use crate::limits::TABLE_ELEMENT_LEN;

/// What one plugin uses of what it may.
#[derive(Debug)]
pub(crate) struct Memory {
    limit: usize,
    used: Mutex<Used>,
}

#[derive(Debug, Default)]
struct Used {
    bytes: usize,
    refused: bool,
}

impl Memory {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            used: Mutex::default(),
        }
    }

    /// Takes this much if it fits.
    pub(crate) fn take(&self, amount: usize) -> bool {
        let mut used = self.lock();
        let after = used.bytes.checked_add(amount);
        match after.filter(|after| *after <= self.limit) {
            Some(after) => {
                used.bytes = after;
                true
            }
            None => false,
        }
    }

    /// Gives back what was taken.
    pub(crate) fn give_back(&self, amount: usize) {
        let mut used = self.lock();
        used.bytes = used.bytes.saturating_sub(amount);
    }

    /// Adds to the reason of an end that its code asked for more than it may
    /// have, which most programs do not survive.
    pub(crate) fn explain(&self, reason: &mut String) {
        if self.was_refused() {
            let most = self.limit / (1024 * 1024);
            reason.push_str(&format!(
                "; it asked for more than its {most} MiB of memory"
            ));
        }
    }

    /// Its code asked for more than it may have, at some time.
    pub(crate) fn was_refused(&self) -> bool {
        self.lock().refused
    }

    pub(crate) fn used(&self) -> usize {
        self.lock().bytes
    }

    pub(crate) fn limit(&self) -> usize {
        self.limit
    }

    fn lock(&self) -> MutexGuard<'_, Used> {
        self.used.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What wasmtime asks before anything grows.
pub(crate) struct Limiter {
    memory: Arc<Memory>,
    last: usize,
}

impl Limiter {
    pub(crate) fn new(memory: Arc<Memory>) -> Self {
        Self { memory, last: 0 }
    }

    fn grow(&mut self, more: usize) -> bool {
        let fits = self.memory.take(more);
        if fits {
            self.last = more;
        } else {
            self.memory.lock().refused = true;
        }
        fits
    }

    /// What was allowed did not come about.
    fn failed(&mut self) {
        self.memory.give_back(std::mem::take(&mut self.last));
    }
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.last = 0;
        let possible = maximum.is_none_or(|maximum| desired <= maximum);
        Ok(possible && self.grow(desired.saturating_sub(current)))
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.failed();
        Ok(())
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.last = 0;
        let possible = maximum.is_none_or(|maximum| desired <= maximum);
        let more = desired
            .saturating_sub(current)
            .saturating_mul(TABLE_ELEMENT_LEN);
        Ok(possible && self.grow(more))
    }

    fn table_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.failed();
        Ok(())
    }

    // How many instances there are is known before it is compiled, and what
    // they have by then of these two not.

    fn tables(&self) -> usize {
        MAX_PART_TABLES
    }

    fn memories(&self) -> usize {
        MAX_PART_MEMORIES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_grows_is_counted_together() {
        let memory = Arc::new(Memory::new(1000));
        let mut limiter = Limiter::new(Arc::clone(&memory));
        assert!(limiter.memory_growing(0, 600, None).expect("an answer"));
        assert!(limiter.table_growing(0, 10, None).expect("an answer"));
        assert!(!limiter.memory_growing(0, 300, None).expect("an answer"));
        let mut reason = "it broke off".to_owned();
        memory.explain(&mut reason);
        assert!(
            reason.ends_with("more than its 0 MiB of memory"),
            "{reason}"
        );
        assert!(memory.take(240));
        assert!(!memory.take(1));
        memory.give_back(240);
        assert!(limiter.memory_growing(600, 840, None).expect("an answer"));
        let error = wasmtime::Error::msg("the system has none");
        limiter.memory_grow_failed(error).expect("no trap");
        assert!(memory.take(240));
    }
}
