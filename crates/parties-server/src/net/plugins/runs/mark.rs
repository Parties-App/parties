//! The mark on the disk that plugins run: it is there before the first of them
//! can end the server, and until the last has ended.

use tokio::sync::{Mutex, watch};

use super::{Fault, Machine};

#[derive(Default)]
pub(super) struct Mark {
    /// How many plugins have not ended, wanted or not.
    running: watch::Sender<usize>,
    /// Held while the mark is written, so that it is not taken away from one
    /// that just begins.
    is_set: Mutex<bool>,
}

/// One plugin among those that have not ended, for as long as this is there.
pub(super) struct Counted<'a>(&'a watch::Sender<usize>);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|running| *running -= 1);
    }
}

impl Mark {
    /// Tells when the number of those that have not ended is another.
    pub fn running(&self) -> watch::Receiver<usize> {
        self.running.subscribe()
    }

    /// One that is about to begin: from now on the mark stays.
    pub fn one_more(&self) -> Counted<'_> {
        self.running.send_modify(|running| *running += 1);
        Counted(&self.running)
    }

    /// Sees to it that the mark is on the disk. Who is not counted among those
    /// that run may lose it at once. `None` when `unwanted` came while others
    /// were writing: where nothing can be written each of them takes a second.
    pub async fn set(
        &self,
        machine: &impl Machine,
        unwanted: impl Future<Output = ()>,
    ) -> Option<Result<(), Fault>> {
        // Only this wait is given up. A mark that is being written may get onto
        // the disk whether anybody waits for it or not, and has to be known.
        let mut is_set = tokio::select! {
            biased;
            () = unwanted => return None,
            is_set = self.is_set.lock() => is_set,
        };
        if !*is_set {
            if let Err(fault) = machine.note_running(true).await {
                return Some(Err(fault));
            }
            *is_set = true;
        }
        Some(Ok(()))
    }

    /// Takes the mark away if nothing runs. False when it could not be. Whoever
    /// stops waiting for it writes it down in another way.
    pub async fn clear(&self, machine: &impl Machine) -> bool {
        let mut is_set = self.is_set.lock().await;
        if *is_set && *self.running.borrow() == 0 {
            *is_set = machine.note_running(false).await.is_err();
            return !*is_set;
        }
        true
    }
}
