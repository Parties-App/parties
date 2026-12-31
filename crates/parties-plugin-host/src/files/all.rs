//! What the files of all plugins take of the disk together.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use crate::limits::{FREE_DISK_KNOWN, MIN_FREE_DISK};
use crate::meter::Count;

/// The files of all plugins that run. Their folders lie on one disk.
#[derive(Debug)]
pub(crate) struct AllFiles {
    limit: u64,
    taken: Mutex<Taken>,
}

#[derive(Debug, Default)]
struct Taken {
    /// What the files are long together, with what they may grow by now.
    bytes: u64,
    /// What is being written and not on the disk yet, so that the disk still
    /// calls it free.
    written: u64,
    /// All bytes that were ever promised to be written.
    ever: u64,
    free: Option<Free>,
}

/// What the disk said last.
#[derive(Clone, Copy, Debug)]
struct Free {
    bytes: u64,
    asked_at: Instant,
    /// What it cannot have known: whatever of [`Taken::ever`] is beyond this.
    known: u64,
}

impl Taken {
    /// Whether the disk keeps enough free when so much more is written.
    /// Without an answer it has to be asked.
    fn has_room(&self, written: u64, now: Instant) -> Option<bool> {
        let free = self.free?;
        let since = self.ever.saturating_sub(free.known);
        let left = free.bytes.saturating_sub(since).saturating_sub(written);
        let is_old = now.saturating_duration_since(free.asked_at) >= FREE_DISK_KNOWN;
        // What was promised since may lie where bytes were before, so when it
        // makes the difference, the disk has to say so itself.
        let is_sure = left >= MIN_FREE_DISK || since == 0;
        (is_sure && !is_old).then_some(left >= MIN_FREE_DISK)
    }
}

impl AllFiles {
    pub(crate) fn new(limit: u64) -> Self {
        Self {
            limit,
            taken: Mutex::default(),
        }
    }

    /// The part of one plugin, which is empty.
    pub(crate) fn part(self: &Arc<Self>) -> Part {
        Part {
            all: Arc::clone(self),
            bytes: 0,
            written: 0,
            shown: Arc::default(),
        }
    }

    /// Puts what a plugin has in the place of what it had, and with that what
    /// it wrote is on the disk.
    fn settle(&self, had: u64, has: u64, written: u64) {
        let mut taken = self.lock();
        taken.bytes = taken.bytes.saturating_sub(had).saturating_add(has);
        taken.written = taken.written.saturating_sub(written);
    }

    fn lock(&self) -> MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How long the files of a plugin are, for others to read. It stays when the
/// plugin has ended, for the files do.
#[derive(Debug)]
pub(crate) struct Shown(Count);

impl Shown {
    /// No plugin has as many bytes.
    const NOT_COUNTED: u64 = u64::MAX;

    /// `None` until its folder was counted.
    pub(crate) fn get(&self) -> Option<u64> {
        Some(self.0.get()).filter(|bytes| *bytes != Self::NOT_COUNTED)
    }
}

impl Default for Shown {
    fn default() -> Self {
        let count = Count::default();
        count.set(Self::NOT_COUNTED);
        Self(count)
    }
}

/// What one plugin has of [`AllFiles`]. It goes back when this is dropped.
#[derive(Debug)]
pub(crate) struct Part {
    all: Arc<AllFiles>,
    bytes: u64,
    written: u64,
    shown: Arc<Shown>,
}

impl Part {
    /// How long the files of the plugin are.
    pub(crate) fn shown(&self) -> Arc<Shown> {
        Arc::clone(&self.shown)
    }

    /// Takes the room for a change before it is made: for files that grow by
    /// so much, and for so many bytes that are written, some of them where
    /// others are already. `free` asks the disk what it has left, which may take
    /// a while: it happens seldom, and no other plugin is kept waiting
    /// meanwhile. The room itself is taken in one step, so that two plugins
    /// cannot both have the last of it.
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::StorageFull`] when there is not enough.
    pub(crate) fn promise(
        &mut self,
        growth: u64,
        written: u64,
        free: impl FnOnce() -> io::Result<u64>,
    ) -> io::Result<()> {
        let mut taken = self.all.lock();
        let now = Instant::now();
        let has_room = match taken.has_room(written, now) {
            Some(has_room) => has_room,
            None => {
                let known = taken.ever - taken.written;
                drop(taken);
                let bytes = free()?;
                taken = self.all.lock();
                let answer = Free {
                    bytes,
                    asked_at: now,
                    known,
                };
                taken.free = Some(answer);
                let since = taken.ever.saturating_sub(known).saturating_add(written);
                bytes.saturating_sub(since) >= MIN_FREE_DISK
            }
        };
        let bytes = taken.bytes.saturating_add(growth);
        let is_within = growth == 0 || bytes <= self.all.limit;
        if !has_room || !is_within {
            return Err(io::ErrorKind::StorageFull.into());
        }
        taken.bytes = bytes;
        taken.written = taken.written.saturating_add(written);
        taken.ever = taken.ever.saturating_add(written);
        self.bytes = self.bytes.saturating_add(growth);
        self.written = self.written.saturating_add(written);
        Ok(())
    }

    /// The change was made or not, and the files of the plugin are this long
    /// now. It counts also when it is more than there is room for: what is
    /// there is there.
    pub(crate) fn settle(&mut self, bytes: u64) {
        self.all.settle(self.bytes, bytes, self.written);
        self.bytes = bytes;
        self.written = 0;
        self.shown.0.set(bytes);
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        self.all.settle(self.bytes, 0, self.written);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn what_is_promised_to_one_is_not_there_for_another() {
        let all = Arc::new(AllFiles::new(1000));
        let (mut first, mut second) = (all.part(), all.part());
        let plenty = || Ok(u64::MAX);
        first.promise(600, 600, plenty).expect("room");
        let full = second.promise(600, 600, plenty).expect_err("no room");
        assert_eq!(full.kind(), io::ErrorKind::StorageFull);
        second.promise(400, 400, plenty).expect("room");
        // Only a part of it came about.
        first.settle(100);
        second.promise(500, 500, plenty).expect("room");
        drop(second);
        first.promise(900, 900, plenty).expect("room");
    }

    #[test]
    fn how_long_the_files_are_is_known_once_they_were_counted_and_stays() {
        let all = Arc::new(AllFiles::new(1000));
        let mut part = all.part();
        let shown = part.shown();
        assert_eq!(shown.get(), None);
        part.settle(0);
        assert_eq!(shown.get(), Some(0));
        part.settle(700);
        drop(part);
        assert_eq!(shown.get(), Some(700));
        // Only the plugin is gone: its room is there for another.
        assert_eq!(all.lock().bytes, 0);
    }

    #[test]
    fn what_is_being_written_is_not_free_any_more() {
        let all = Arc::new(AllFiles::new(u64::MAX));
        let (mut first, mut second) = (all.part(), all.part());
        let free = || Ok(MIN_FREE_DISK + 100);
        // Also where a file has its bytes already: the disk may not.
        first.promise(0, 60, free).expect("room");
        assert!(second.promise(0, 60, free).is_err());
        second.promise(0, 40, free).expect("room");
        first.settle(60);
        second.promise(0, 60, free).expect("room");
    }

    #[test]
    fn the_disk_is_asked_once_a_second_and_what_was_promised_since_is_taken_off() {
        let all = Arc::new(AllFiles::new(u64::MAX));
        let mut part = all.part();
        let asked = Cell::new(0);
        let free = |bytes: u64| {
            let asked = &asked;
            move || {
                asked.set(asked.get() + 1);
                Ok(MIN_FREE_DISK + bytes)
            }
        };
        for _ in 0..10 {
            part.promise(1, 10, free(100)).expect("room");
            part.settle(1);
        }
        assert_eq!(asked.get(), 1);
        // By now it may be full. It says itself whether it is.
        assert!(part.promise(1, 10, free(0)).is_err());
        assert_eq!(asked.get(), 2);
        // And then nobody asks again for a while.
        assert!(part.promise(1, 10, free(100)).is_err());
        assert_eq!(asked.get(), 2);
        if let Some(free) = &mut all.lock().free {
            free.asked_at = free.asked_at.checked_sub(FREE_DISK_KNOWN).expect("a time");
        }
        part.promise(1, 10, free(100)).expect("room");
        assert_eq!(asked.get(), 3);
    }

    #[test]
    fn nobody_waits_while_another_asks_the_disk() {
        let all = Arc::new(AllFiles::new(1000));
        let (mut first, second) = (all.part(), all.part());
        let kept = Cell::new(None);
        let other = || {
            let (done, waits) = mpsc::channel();
            let mut second = second;
            std::thread::spawn(move || {
                let promised = second.promise(700, 700, || Ok(u64::MAX));
                done.send((promised.is_ok(), second))
                    .expect("it is waited for");
            });
            let answer = waits.recv_timeout(Duration::from_secs(10));
            let (is_promised, second) = answer.expect("nobody holds it up");
            assert!(is_promised);
            // What the other one has now is not there for the first any more.
            kept.set(Some(second));
            Ok(u64::MAX)
        };
        assert!(first.promise(700, 700, other).is_err());
        first.promise(300, 300, || Ok(u64::MAX)).expect("room");
    }
}
