//! Work on the disk that holds nobody up: each wait for it has an end, and what
//! was begun goes on behind it.

use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::limits::{PAGE_DISK_WORK_AT_ONCE, PAGE_NOTES_TIMEOUT};

/// Who works on the disk for the pages of plugins. All of it is done on threads
/// for what may take its time, and on no more than a few, however long the disk
/// does not answer.
#[derive(Clone)]
pub(super) struct Disk {
    runtime: Handle,
    places: Arc<Semaphore>,
}

impl Disk {
    pub fn new(runtime: Handle) -> Self {
        Self {
            runtime,
            places: Arc::new(Semaphore::new(PAGE_DISK_WORK_AT_ONCE)),
        }
    }

    /// Does this and waits for it. `None` when it takes too long. If it has no
    /// place among those that work by then it never begins; one that has may
    /// still wait for a thread, and is done late.
    pub async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let done = async {
            // It never closes.
            let place = Arc::clone(&self.places).acquire_owned().await.ok()?;
            let work = move || {
                let _place = place;
                work()
            };
            self.runtime.spawn_blocking(work).await.ok()
        };
        self.in_time(done).await.flatten()
    }

    /// Does this in any case, whenever that is.
    pub fn later(&self, work: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
        let Self { runtime, places } = self.clone();
        let blocking = runtime.clone();
        runtime.spawn(async move {
            let place = places.acquire_owned().await;
            let work = move || {
                let _place = place;
                work();
            };
            // It fails only with the runtime.
            let _ = blocking.spawn_blocking(work).await;
        })
    }

    /// Waits for this, but not for ever.
    pub async fn in_time<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let done = timeout(PAGE_NOTES_TIMEOUT, work).await;
        if done.is_err() {
            tracing::warn!("the disk is too slow for the notes about the pages of plugins");
        }
        done.ok()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use tokio::runtime::{Builder, Runtime};
    use tokio::time::{Instant, sleep};

    use super::*;

    /// A disk apart from the clock of the test, with something in each of its
    /// places that lasts until the sender goes.
    async fn stuck() -> (Runtime, Disk, Vec<Sender<()>>) {
        let runtime = Builder::new_multi_thread().build().expect("a runtime");
        let disk = Disk::new(runtime.handle().clone());
        let mut hold = Vec::new();
        for _ in 0..PAGE_DISK_WORK_AT_ONCE {
            let (answers, answered) = channel::<()>();
            let (begins, begun) = tokio::sync::oneshot::channel();
            disk.later(move || {
                let _ = begins.send(());
                let _ = answered.recv();
            });
            begun.await.expect("there is a place");
            hold.push(answers);
        }
        (runtime, disk, hold)
    }

    #[tokio::test]
    async fn a_disk_that_does_not_answer_is_waited_for_for_five_seconds() {
        let (runtime, disk, hold) = stuck().await;
        let (does, done) = channel();
        tokio::time::pause();
        let began = Instant::now();
        let looks = does.clone();
        let found = disk.work(move || looks.send("looked for")).await;
        assert!(found.is_none());
        // The clock of the runtime is as good as a millisecond.
        assert_eq!(began.elapsed().as_secs(), PAGE_NOTES_TIMEOUT.as_secs());
        let away = disk.later(move || does.send("taken away").expect("somebody waits"));
        assert!(disk.in_time(away).await.is_none());
        assert_eq!(began.elapsed().as_secs(), 2 * PAGE_NOTES_TIMEOUT.as_secs());
        tokio::time::resume();

        // What nobody waits for any more is not begun, but for what has to be.
        drop(hold);
        assert_eq!(disk.work(|| 1).await, Some(1));
        let said = tokio::task::spawn_blocking(move || done.iter().collect::<Vec<_>>());
        assert_eq!(said.await.expect("both are gone"), ["taken away"]);
        runtime.shutdown_background();
    }

    /// One that is slow is waited for.
    #[tokio::test(start_paused = true)]
    async fn a_slow_disk_has_its_time() {
        let disk = Disk::new(Handle::current());
        let nearly = PAGE_NOTES_TIMEOUT * 9 / 10;
        assert_eq!(disk.in_time(sleep(nearly)).await, Some(()));
        assert_eq!(disk.in_time(sleep(nearly * 2)).await, None);
    }
}
