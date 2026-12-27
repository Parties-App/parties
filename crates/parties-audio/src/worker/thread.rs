//! The thread the worker runs on.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use super::{WORKER_TICK_MS, WorkerCore};

/// The worker on its thread.
pub struct AudioWorker {
    thread: Option<JoinHandle<WorkerCore>>,
    stop: Arc<AtomicBool>,
}

impl core::fmt::Debug for AudioWorker {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AudioWorker")
            .field("running", &self.thread.is_some())
            .finish_non_exhaustive()
    }
}

impl AudioWorker {
    /// Starts a thread named `parties-audio` that raises its priority and
    /// then steps `core` every [`WORKER_TICK_MS`] until it is stopped.
    /// The clock it gives the core is [`crate::clock`]: the same for
    /// every worker of the process, so that the times in
    /// [`WorkerConfig::stream_clocks`](super::WorkerConfig::stream_clocks)
    /// can be read from outside.
    pub fn spawn(mut core: WorkerCore) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("parties-audio".into())
            .spawn(move || {
                crate::priority::raise_worker();
                while !stop_flag.load(Ordering::Relaxed) {
                    core.step(crate::clock::now_us());
                    std::thread::sleep(Duration::from_millis(WORKER_TICK_MS));
                }
                core
            })?;
        Ok(Self {
            thread: Some(thread),
            stop,
        })
    }

    /// Whether the thread has ended. Before [`AudioWorker::stop`] only a
    /// panic ends it. One that has not begun yet, or that the system lets
    /// wait, has not ended.
    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Stops the thread and gives the core back, with its counters. `None`
    /// when the thread panicked.
    pub fn stop(mut self) -> Option<WorkerCore> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().and_then(|thread| thread.join().ok())
    }
}

impl Drop for AudioWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
