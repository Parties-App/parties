//! When a part may be looked for or fetched: what did not come waits, and the
//! faces have a pace. Both are the session's, whatever the server names and
//! however often it is connected anew.

use core::time::Duration;
use std::collections::{BTreeMap, VecDeque};

use tokio::time::Instant;

use super::Asker;
use crate::limits::{
    FACE_FETCHES, FACE_READS, MAX_FAILED_PARTS, PART_FETCH_EVERY, PART_RETRY_MAX, PART_RETRY_MIN,
};
use crate::page::Pace;
use crate::parts::{PartError, PartName};

struct Failed {
    error: PartError,
    times: u32,
    /// When it did so last.
    at: Instant,
    /// `None`: it does not get better by asking again.
    again: Option<Instant>,
}

/// What the server names is up to it, and may be one thing now and another
/// then. So nothing here is forgotten because it is not named.
pub(super) struct Waits {
    /// The parts that did not come: at most [`MAX_FAILED_PARTS`], and the one
    /// longest ago makes room.
    failed: BTreeMap<PartName, Failed>,
    /// What was fetched within [`PART_FETCH_EVERY`], the faces left out, and
    /// when that began: the one longest ago first, [`MAX_FAILED_PARTS`] at most.
    fetched: VecDeque<(PartName, Instant)>,
    reads: Pace,
    fetches: Pace,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            failed: BTreeMap::new(),
            fetched: VecDeque::new(),
            reads: Pace::of(FACE_READS),
            fetches: Pace::of(FACE_FETCHES),
        }
    }
}

impl Waits {
    pub fn has_failed(&mut self, name: &PartName, error: &PartError, now: Instant) {
        let times = self.failed.get(name).map_or(0, |failed| failed.times);
        if times == 0 && self.failed.len() == MAX_FAILED_PARTS {
            let oldest = self.failed.iter().min_by_key(|(_, failed)| failed.at);
            if let Some(oldest) = oldest.map(|(name, _)| name.clone()) {
                self.failed.remove(&oldest);
            }
        }
        let failed = Failed {
            error: error.clone(),
            times: times.saturating_add(1),
            at: now,
            again: wait_after(error, times).map(|wait| now + wait),
        };
        self.failed.insert(name.clone(), failed);
    }

    pub fn has_come(&mut self, name: &PartName) {
        self.failed.remove(name);
    }

    /// What went wrong with a part that is not to be tried now. For a person it
    /// is, unless that leads nowhere; what the client asks for by itself waits as
    /// long as before.
    pub fn error(&self, name: &PartName, by: Asker, now: Instant) -> Option<&PartError> {
        let failed = self.failed.get(name)?;
        let waits = |again| by == Asker::Client && again > now;
        failed.again.is_none_or(waits).then_some(&failed.error)
    }

    /// When a part that is no face may be fetched: now, or later where it was a
    /// moment ago, whoever wanted it and whatever became of it.
    pub fn fetch_at(&self, name: &PartName, now: Instant) -> Instant {
        let mut fetched = self.fetched.iter();
        let last = fetched.rfind(|(fetched, _)| fetched == name);
        last.map_or(now, |(_, at)| (*at + PART_FETCH_EVERY).max(now))
    }

    pub fn fetch_starts(&mut self, name: &PartName, now: Instant) {
        let is_over = |at: Instant| now.duration_since(at) >= PART_FETCH_EVERY;
        while self.fetched.len() == MAX_FAILED_PARTS
            || self.fetched.front().is_some_and(|(_, at)| is_over(*at))
        {
            self.fetched.pop_front();
        }
        self.fetched.push_back((name.clone(), now));
    }

    /// When a face may be fetched, or looked for where it may be kept: a moment
    /// that has passed for now, `None` for never.
    pub fn face_at(&self, name: &PartName, fetches: bool, now: Instant) -> Option<Instant> {
        let pace = if fetches { &self.fetches } else { &self.reads };
        let at = pace.next_at(now);
        match self.failed.get(name) {
            Some(failed) => failed.again.map(|again| again.max(at)),
            None => Some(at),
        }
    }

    /// A face is looked for, or fetched.
    pub fn face_starts(&mut self, fetches: bool, now: Instant) {
        let pace = if fetches {
            &mut self.fetches
        } else {
            &mut self.reads
        };
        // It was asked before when this may be.
        let _ = pace.take(now);
    }
}

/// How long a part that did not come is not asked for, after so many times
/// before. `None`: for as long as it is remembered.
fn wait_after(error: &PartError, times: u32) -> Option<Duration> {
    match error {
        error if error.is_final() => None,
        PartError::Wrong => Some(PART_RETRY_MAX),
        _ => {
            let longer = 2_u32.saturating_pow(times);
            Some(PART_RETRY_MIN.saturating_mul(longer).min(PART_RETRY_MAX))
        }
    }
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::PackageError;

    use super::*;
    use crate::parts::PartKind;
    use crate::transfer::TransferError;

    fn face(mark: usize) -> PartName {
        PartName {
            plugin: format!("org.example.p{mark:04}"),
            kind: PartKind::Face,
            sha512: [1; 64],
        }
    }

    #[test]
    fn a_part_that_did_not_come_waits_longer_each_time() {
        let broke_off = PartError::NotSent(TransferError::Truncated);
        let waits: Vec<_> = (0..9).map(|times| wait_after(&broke_off, times)).collect();
        let seconds = [5, 10, 20, 40, 80, 160, 320, 600, 600];
        assert_eq!(waits, seconds.map(|wait| Some(Duration::from_secs(wait))));
        assert_eq!(
            wait_after(&PartError::TooSlow, u32::MAX),
            Some(PART_RETRY_MAX)
        );
        // Other bytes than were named are not asked for again and again, and
        // what cannot be read is the same the next time.
        assert_eq!(wait_after(&PartError::Wrong, 0), Some(PART_RETRY_MAX));
        let unreadable = PartError::Unreadable(PackageError::TooLarge { most: 1 });
        for error in [
            unreadable,
            PartError::OfAnother,
            PartError::Broken,
            PartError::TooLong { size: 2, max: 1 },
        ] {
            assert_eq!(wait_after(&error, 0), None);
        }
    }

    /// What a person presses for is tried, and the client by itself waits on, for
    /// longer each time that fails too. What is the same the next time is tried
    /// for nobody.
    #[cfg(feature = "run-plugins")]
    #[test]
    fn a_person_need_not_wait_and_shortens_no_wait() {
        let (mut waits, start) = (Waits::default(), Instant::now());
        let at = |second| start + Duration::from_secs(second);
        for (error, longest) in [(PartError::TooSlow, 5), (PartError::Wrong, 600)] {
            let part = face(longest as usize);
            waits.has_failed(&part, &error, start);
            assert_eq!(waits.error(&part, Asker::Person, start), None);
            let last = at(longest - 1);
            assert_eq!(waits.error(&part, Asker::Client, last), Some(&error));
            assert_eq!(waits.error(&part, Asker::Client, at(longest)), None);
        }
        // It fails once more, and the wait is twice as long.
        let part = face(5);
        waits.has_failed(&part, &PartError::TooSlow, at(1));
        assert!(waits.error(&part, Asker::Client, at(10)).is_some());
        assert_eq!(waits.error(&part, Asker::Client, at(11)), None);

        for error in [PartError::Broken, PartError::OfAnother] {
            waits.has_failed(&face(1), &error, start);
            for by in [Asker::Client, Asker::Person] {
                assert_eq!(waits.error(&face(1), by, at(100_000)), Some(&error));
            }
        }
    }

    #[test]
    fn no_part_is_fetched_twice_within_two_seconds() {
        let (mut waits, start) = (Waits::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(waits.fetch_at(&face(1), start), start);
        waits.fetch_starts(&face(1), start);
        assert_eq!(waits.fetch_at(&face(1), at(10)), at(2000));
        assert_eq!(waits.fetch_at(&face(2), at(10)), at(10), "another one");
        assert_eq!(waits.fetch_at(&face(1), at(2500)), at(2500));
        waits.fetch_starts(&face(1), at(2000));
        assert_eq!(waits.fetched.len(), 1, "what is over is forgotten");
        assert_eq!(waits.fetch_at(&face(1), at(2010)), at(4000));
        for one in 0..2 * MAX_FAILED_PARTS {
            waits.fetch_starts(&face(one), at(2020));
        }
        assert_eq!(waits.fetched.len(), MAX_FAILED_PARTS);
    }

    #[test]
    fn the_failure_longest_ago_makes_room() {
        let (mut waits, start) = (Waits::default(), Instant::now());
        let at = |second: usize| start + Duration::from_millis(second as u64);
        for one in 0..MAX_FAILED_PARTS {
            waits.has_failed(&face(one), &PartError::Broken, at(one));
        }
        // The first fails again, so that the second is the oldest.
        waits.has_failed(&face(0), &PartError::Broken, at(MAX_FAILED_PARTS));
        assert_eq!(waits.failed.len(), MAX_FAILED_PARTS);
        let last = at(MAX_FAILED_PARTS + 1);
        waits.has_failed(&face(MAX_FAILED_PARTS), &PartError::Broken, last);
        assert_eq!(waits.failed.len(), MAX_FAILED_PARTS);
        let known = |one| waits.error(&face(one), Asker::Client, last).is_some();
        assert_eq!([0, 1, 2].map(known), [true, false, true]);
        assert!(known(MAX_FAILED_PARTS));
    }

    #[test]
    fn faces_are_read_and_fetched_at_their_pace() {
        for (fetches, limit) in [(false, FACE_READS), (true, FACE_FETCHES)] {
            let (mut waits, now) = (Waits::default(), Instant::now());
            for one in 0..limit.burst as usize {
                assert_eq!(waits.face_at(&face(one), fetches, now), Some(now));
                waits.face_starts(fetches, now);
            }
            let next = now + limit.interval();
            assert_eq!(waits.face_at(&face(0), fetches, now), Some(next));
            // The other pace is not touched.
            assert_eq!(waits.face_at(&face(0), !fetches, now), Some(now));
            waits.has_failed(&face(0), &PartError::Broken, now);
            assert_eq!(waits.face_at(&face(0), fetches, now), None);
            assert_eq!(waits.face_at(&face(1), fetches, next), Some(next));
        }
    }
}
