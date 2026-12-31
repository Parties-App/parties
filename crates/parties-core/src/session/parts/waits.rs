//! When a part may be looked for or fetched: what did not come waits, and the
//! faces have a pace. Both are the session's, whatever the server names and
//! however often it is connected anew.

use core::time::Duration;
use std::collections::BTreeMap;

use tokio::time::Instant;

use crate::limits::{FACE_FETCHES, FACE_READS, MAX_FAILED_PARTS, PART_RETRY_MAX, PART_RETRY_MIN};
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
    reads: Pace,
    fetches: Pace,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            failed: BTreeMap::new(),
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

    /// What went wrong with a part that is not to be tried now.
    pub fn error(&self, name: &PartName, now: Instant) -> Option<&PartError> {
        let failed = self.failed.get(name)?;
        let waits = failed.again.is_none_or(|again| again > now);
        waits.then_some(&failed.error)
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

/// Whether a part that ended so is not asked for any more.
pub(super) fn is_final(error: &PartError) -> bool {
    wait_after(error, 0).is_none()
}

/// How long a part that did not come is not asked for, after so many times
/// before. `None`: for as long as it is remembered.
fn wait_after(error: &PartError, times: u32) -> Option<Duration> {
    match error {
        PartError::Unreadable(_)
        | PartError::OfAnother
        | PartError::Broken
        | PartError::TooLong { .. } => None,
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
        let known = |one| waits.error(&face(one), last).is_some();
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
