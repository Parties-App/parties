//! Where the queue of the system leaves a picture for the capture thread:
//! one place, and a newer picture takes it from an older one.
//!
//! The system ends a capture on a queue of its own too. The first reason it
//! gives counts, whatever comes after it, and a picture that still waits
//! then is not handed out.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::source::{FrameDetail, SourceError};

/// A picture as the queue of the system gave it.
pub(in crate::source) struct Drawn<P> {
    pub(in crate::source) buffer: P,
    /// When it was made, on the pipelines' clock.
    pub(in crate::source) at_us: Option<i64>,
    /// The share of its area that changed, where the system says.
    pub(in crate::source) changed: Option<f32>,
}

struct Waiting<P> {
    newest: Option<Drawn<P>>,
    /// Pictures that were replaced by a newer one before they were taken.
    merged: u32,
    /// Why the system ended the capture.
    ended: Option<SourceError>,
}

impl<P> Default for Waiting<P> {
    fn default() -> Self {
        Self {
            newest: None,
            merged: 0,
            ended: None,
        }
    }
}

/// The place for a picture in a buffer `P`.
pub(in crate::source) struct Inbox<P> {
    waiting: Mutex<Waiting<P>>,
    arrived: Condvar,
}

impl<P> Default for Inbox<P> {
    fn default() -> Self {
        Self {
            waiting: Mutex::default(),
            arrived: Condvar::new(),
        }
    }
}

impl<P> Inbox<P> {
    fn lock(&self) -> MutexGuard<'_, Waiting<P>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in crate::source) fn put(&self, drawn: Drawn<P>) {
        let mut waiting = self.lock();
        if waiting.newest.replace(drawn).is_some() {
            waiting.merged = waiting.merged.saturating_add(1);
        }
        drop(waiting);
        self.arrived.notify_one();
    }

    pub(in crate::source) fn end(&self, why: SourceError) {
        self.lock().ended.get_or_insert(why);
        self.arrived.notify_one();
    }

    /// Why the system ended the capture, waited for at most `wait`: a
    /// capture may be found standing still before the system says why.
    pub(in crate::source) fn why_ended(&self, wait: Duration) -> Option<SourceError> {
        self.arrived
            .wait_timeout_while(self.lock(), wait, |waiting| waiting.ended.is_none())
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .ended
            .clone()
    }

    /// Forgets what waits.
    pub(in crate::source) fn clear(&self) {
        *self.lock() = Waiting::default();
    }

    /// The newest picture and what is known of it, waited for at most
    /// `wait`.
    pub(in crate::source) fn take(
        &self,
        wait: Duration,
    ) -> Result<Option<(P, FrameDetail)>, SourceError> {
        let mut waiting = self
            .arrived
            .wait_timeout_while(self.lock(), wait, |waiting| {
                waiting.newest.is_none() && waiting.ended.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        if let Some(why) = &waiting.ended {
            return Err(why.clone());
        }
        Ok(waiting.newest.take().map(|drawn| {
            let detail = FrameDetail {
                composed_us: drawn.at_us,
                changed: drawn.changed,
                merged: core::mem::take(&mut waiting.merged),
            };
            (drawn.buffer, detail)
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::source::SourceKind;

    const HELD: SourceError = SourceError::InUse(SourceKind::Camera);
    const GONE: SourceError = SourceError::Closed(SourceKind::Camera);
    /// Longer than any of these tests runs.
    const LONG: Duration = Duration::from_secs(60);

    fn picture(number: u32) -> Drawn<u32> {
        Drawn {
            buffer: number,
            at_us: Some(i64::from(number)),
            changed: None,
        }
    }

    #[test]
    fn the_newest_picture_is_taken_and_the_ones_it_replaced_are_counted() {
        let inbox = Inbox::default();
        for number in 1..=3 {
            inbox.put(picture(number));
        }
        let (taken, detail) = inbox.take(Duration::ZERO).unwrap().expect("a picture");
        assert_eq!(taken, 3);
        assert_eq!(detail.composed_us, Some(3));
        assert_eq!(detail.merged, 2);
        // It is handed out once.
        assert!(inbox.take(Duration::ZERO).unwrap().is_none());
        inbox.put(picture(4));
        let (_, detail) = inbox.take(Duration::ZERO).unwrap().expect("a picture");
        assert_eq!(detail.merged, 0);
    }

    #[test]
    fn the_first_reason_of_an_end_counts_and_no_picture_comes_after_it() {
        let inbox = Inbox::default();
        inbox.put(picture(1));
        inbox.end(HELD);
        // The session stops because it was interrupted, and says that too.
        inbox.end(GONE);
        inbox.put(picture(2));
        assert_eq!(inbox.take(Duration::ZERO), Err(HELD));
        assert_eq!(inbox.take(Duration::ZERO), Err(HELD), "it stays ended");
        assert_eq!(inbox.why_ended(Duration::ZERO), Some(HELD));
    }

    #[test]
    fn a_reason_that_comes_late_is_waited_for_and_one_that_never_comes_is_not() {
        let inbox = Arc::new(Inbox::<u32>::default());
        assert_eq!(inbox.why_ended(Duration::ZERO), None);
        // A picture that comes meanwhile says nothing about an end.
        inbox.put(picture(1));
        assert_eq!(inbox.why_ended(Duration::from_millis(1)), None);
        let told = Arc::clone(&inbox);
        let system = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            told.end(HELD);
        });
        assert_eq!(inbox.why_ended(LONG), Some(HELD));
        system.join().unwrap();
    }

    #[test]
    fn an_end_wakes_who_waits_for_a_picture() {
        let inbox = Arc::new(Inbox::<u32>::default());
        let told = Arc::clone(&inbox);
        let system = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            told.end(GONE);
        });
        assert_eq!(inbox.take(LONG), Err(GONE));
        system.join().unwrap();
    }

    #[test]
    fn a_capture_that_begins_anew_knows_nothing_of_the_one_before() {
        let inbox = Inbox::default();
        inbox.put(picture(1));
        inbox.put(picture(2));
        inbox.end(GONE);
        inbox.clear();
        assert_eq!(inbox.take(Duration::ZERO), Ok(None));
        inbox.put(picture(3));
        let (taken, detail) = inbox.take(Duration::ZERO).unwrap().expect("a picture");
        assert_eq!((taken, detail.merged), (3, 0));
    }
}
