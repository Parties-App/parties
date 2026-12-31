//! What is kept beside the code of a page: the time its call has left, and what
//! it asked of its client.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use parties_proto::limits::{PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE};
use wasmtime::component::HasData;
use wasmtime::{StoreContextMut, UpdateDeadline};

use super::open::Shared;
use crate::bindings::client::parties::plugin::ui;
use crate::bindings::types;
use crate::bucket::Bucket;
use crate::limits::{PAGE_FIRST_CALL, PAGE_SOUNDS_A_SECOND, SLICE, WAKE_AFTER_AT_LEAST};
use crate::memory::Limiter;
use crate::meter::{Slice, lock};

/// Says what time it is in the party, in milliseconds since the Unix epoch.
pub type PartyTime = Arc<dyn Fn() -> u64 + Send + Sync>;

/// What all pages of a member in one party send together: 40 messages a
/// second, and 80 at once after a quiet time. Its owner keeps it for as long as
/// the party is there, so that a page that is closed and opened again has no
/// new 80.
#[derive(Clone, Debug)]
pub struct Sending(Arc<Mutex<Bucket>>);

impl Default for Sending {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl Sending {
    fn new(now: Instant) -> Self {
        let a_second = f64::from(PAGE_MESSAGES_A_SECOND);
        let bucket = Bucket::new(a_second, f64::from(PAGE_MESSAGES_AT_ONCE), now);
        Self(Arc::new(Mutex::new(bucket)))
    }

    /// Counts a message if it may be sent now.
    pub(super) fn take(&self, now: Instant) -> bool {
        take_one(&mut lock(&self.0), now)
    }
}

fn take_one(bucket: &mut Bucket, now: Instant) -> bool {
    let is_there = bucket.saved(now) >= 1.0;
    if is_there {
        bucket.take(1.0);
    }
    is_there
}

/// How long a page sleeps that asked for this.
fn until_woken(ms: u32) -> Duration {
    Duration::from_millis(ms.into()).max(WAKE_AFTER_AT_LEAST)
}

/// The sounds a page may ask for.
fn sounds(now: Instant) -> Bucket {
    #[expect(clippy::cast_precision_loss, reason = "it is four")]
    let sounds = PAGE_SOUNDS_A_SECOND as f64;
    Bucket::new(sounds, sounds, now)
}

/// The time a call has.
///
/// It is counted in slices the call was given, those included in which the host
/// worked for it, and not with a clock: when the
/// system takes the processor away in the middle of one, that slice is over
/// afterwards and counts once, however long it was away. What passes while a
/// page waits for its share does not count at all. So a computer that is busy
/// with other things ends a short call only when it interrupts it once for each
/// slice.
#[derive(Debug)]
pub(super) struct CallTime {
    slices: u128,
}

impl CallTime {
    /// A call begins that may take this long.
    pub(super) fn of(time: Duration) -> Self {
        Self {
            slices: time.as_nanos().div_ceil(SLICE.as_nanos()),
        }
    }

    /// A slice is over. Whether there is another. The first one began before
    /// the call, so there is one more than the time says.
    fn next(&mut self) -> bool {
        let is_left = self.slices > 0;
        self.slices = self.slices.saturating_sub(1);
        is_left
    }
}

/// A call took too long.
#[derive(Debug, thiserror::Error)]
#[error("the call takes too long")]
pub(super) struct TooLong;

/// What wasmtime keeps beside the code of a page.
pub(super) struct Calls {
    pub(super) limiter: Limiter,
    pub(super) time: CallTime,
    /// The one that runs now.
    pub(super) slice: Arc<Slice>,
    /// When the page wants to be woken.
    pub(super) wake_at: Option<Instant>,
    shared: Arc<Shared>,
    sending: Sending,
    sounds: Bucket,
    now: PartyTime,
}

impl Calls {
    pub(super) fn new(
        shared: Arc<Shared>,
        sending: Sending,
        now: PartyTime,
        limiter: Limiter,
        slice: Arc<Slice>,
    ) -> Self {
        Self {
            limiter,
            time: CallTime::of(PAGE_FIRST_CALL),
            slice,
            wake_at: None,
            shared,
            sending,
            sounds: sounds(Instant::now()),
            now,
        }
    }

    /// A slice is over. An error when it was the last one of the call.
    pub(super) fn count_slice(&mut self) -> Result<(), TooLong> {
        self.time.next().then_some(()).ok_or(TooLong)
    }

    /// What happens when wasmtime sees that a slice is over.
    pub(super) fn slice_ended(
        mut store: StoreContextMut<'_, Self>,
    ) -> wasmtime::Result<UpdateDeadline> {
        store.data_mut().count_slice()?;
        Ok(UpdateDeadline::Yield(1))
    }

    /// Whether the page is to be woken now, which happens once.
    pub(super) fn wakes(&mut self, now: Instant) -> bool {
        self.wake_at.take_if(|at| *at <= now).is_some()
    }

    /// Whether this is on its way to the server part.
    pub(super) fn send(&self, data: &[u8]) -> bool {
        let sending = &self.sending;
        let may_send = || sending.take(Instant::now());
        self.shared.say(|desk| desk.send(data, may_send))
    }

    pub(super) fn wake_after(&mut self, ms: u32) {
        self.wake_at = Some(Instant::now() + until_woken(ms));
    }

    /// Counts a sound if one may be asked for now.
    pub(super) fn may_cue(&mut self, now: Instant) -> bool {
        take_one(&mut self.sounds, now)
    }

    pub(super) fn cue(&self, name: &str) {
        self.shared.say(|desk| desk.cue(name));
    }

    /// The time of the party.
    pub(super) fn now(&self) -> u64 {
        (self.now)()
    }
}

impl types::Host for Calls {}

impl ui::Host for Calls {}

impl HasData for Calls {
    type Data<'a> = &'a mut Self;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::PAGE_CALL;

    #[test]
    fn a_call_has_as_many_slices_as_its_time() {
        for (time, slices) in [(PAGE_CALL, 10), (PAGE_FIRST_CALL, 200)] {
            let mut call = CallTime::of(time);
            for slice in 0..slices {
                assert!(call.next(), "{slice} of {time:?}");
            }
            assert!(!call.next(), "{time:?}");
        }
    }

    #[test]
    fn so_many_messages_are_sent_at_once_and_a_second() {
        let start = Instant::now();
        let sending = Sending::new(start);
        let count = |now: Instant| (0..1000).filter(|_| sending.clone().take(now)).count();
        assert_eq!(count(start), 80);
        assert_eq!(count(start + Duration::from_secs(1)), 40);
        assert_eq!(count(start + Duration::from_secs(60)), 80);
    }

    #[test]
    fn a_page_sleeps_for_a_while_at_least() {
        for (asked, ms) in [(0, 33), (33, 33), (34, 34), (u32::MAX, u32::MAX)] {
            assert_eq!(until_woken(asked), Duration::from_millis(ms.into()));
        }
    }

    #[test]
    fn so_many_sounds_are_asked_for_at_once_and_a_second() {
        let start = Instant::now();
        let mut sounds = sounds(start);
        let mut count = |now: Instant| (0..100).filter(|_| take_one(&mut sounds, now)).count();
        assert_eq!(count(start), 4);
        assert_eq!(count(start + Duration::from_millis(249)), 0);
        assert_eq!(count(start + Duration::from_millis(250)), 1);
        assert_eq!(count(start + Duration::from_secs(60)), 4);
    }
}
