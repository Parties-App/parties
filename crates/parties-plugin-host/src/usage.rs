//! What a plugin takes of the machine, for whoever lists the plugins.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::files::Shown;
use crate::memory::Memory;
use crate::meter::Count;

/// What a run takes at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Bytes of memory.
    pub memory: u64,
    /// The most it may have.
    pub memory_limit: u64,
    /// Bytes of the files in its folder; `None` until they were counted, which
    /// is the first a run does. When the run is over it is what it left.
    pub disk: Option<u64>,
    /// The most they may have.
    pub disk_limit: u64,
    /// How long its code has run.
    pub processor: Duration,
    /// How long ago the run began.
    pub running: Duration,
}

/// Says what a run takes, on any thread and without waiting for it. It
/// outlives the run.
#[derive(Clone, Debug)]
pub struct Meter {
    pub(crate) memory: Arc<Memory>,
    pub(crate) disk: Arc<Shown>,
    pub(crate) disk_limit: u64,
    /// Microseconds.
    pub(crate) processor: Arc<Count>,
    pub(crate) since: Instant,
}

impl Meter {
    /// What it takes now.
    #[must_use]
    pub fn read(&self) -> Usage {
        let bytes = |amount: usize| u64::try_from(amount).unwrap_or(u64::MAX);
        Usage {
            memory: bytes(self.memory.used()),
            memory_limit: bytes(self.memory.limit()),
            disk: self.disk.get(),
            disk_limit: self.disk_limit,
            processor: Duration::from_micros(self.processor.get()),
            running: self.since.elapsed(),
        }
    }
}
