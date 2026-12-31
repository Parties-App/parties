//! Whose code may run (docs/architecture/21-plugins.md, section 4.3).
//!
//! Every plugin has a share of one core and saves up at most a second of it.
//! All of them, and compiling, have a share of the machine. Time is given in
//! slices and settled afterwards with what it really was. It is time on the
//! clock and not of the core: on a machine that is busy with other things a
//! plugin gets less for its share, never more.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::bucket::Bucket;
use crate::limits::{PLACE_KEPT, REST, SAVED, SLICE};

/// What plugins may take of this machine where nobody says otherwise, in
/// percent of one core.
pub(crate) fn half_of_the_machine() -> u32 {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    u32::try_from(cores).map_or(u32::MAX, |cores| cores.saturating_mul(50))
}

/// What a plugin that asks for time is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// It may run for a [`SLICE`].
    Now,
    /// It asks again after this long.
    After(Duration),
}

/// The share of one plugin.
struct Share {
    bucket: Bucket,
    /// It used up what it had and waits until it is worth to go on.
    resting: bool,
    /// Seconds it has run, or what it is held for having run: whoever did
    /// nothing for long must not have the machine for itself afterwards.
    used: f64,
    /// When it last asked although the machine had no time for it. It has its
    /// place in the line for [`PLACE_KEPT`] from then on.
    in_line: Option<Instant>,
}

impl Share {
    fn waits(&self, now: Instant) -> bool {
        let asked = self.in_line;
        asked.is_some_and(|asked| now.saturating_duration_since(asked) < PLACE_KEPT)
    }
}

/// The shares of all plugins. It takes the time as an argument.
pub(crate) struct Processor {
    all: Bucket,
    shares: BTreeMap<u64, Share>,
    next: u64,
    /// What the one who ran last from the line had used by then.
    level: f64,
}

impl Processor {
    /// `percent` of one core for all of them.
    pub(crate) fn new(percent: u32, now: Instant) -> Self {
        let a_second = f64::from(percent.max(1)) / 100.0;
        Self {
            all: Bucket::new(a_second, a_second * SAVED.as_secs_f64(), now),
            shares: BTreeMap::new(),
            next: 0,
            level: 0.0,
        }
    }

    /// Another plugin, with `percent` of one core.
    pub(crate) fn join(&mut self, percent: u32, now: Instant) -> u64 {
        let id = self.next;
        self.next += 1;
        let a_second = f64::from(percent.max(1)) / 100.0;
        let share = Share {
            bucket: Bucket::new(a_second, SAVED.as_secs_f64(), now),
            resting: false,
            used: self.level,
            in_line: None,
        };
        self.shares.insert(id, share);
        id
    }

    /// The plugin is gone.
    pub(crate) fn leave(&mut self, id: u64) {
        self.shares.remove(&id);
    }

    /// The plugin has something to do.
    pub(crate) fn ask(&mut self, id: u64, now: Instant) -> Turn {
        let level = self.level;
        let Some(share) = self.shares.get_mut(&id) else {
            return Turn::After(REST);
        };
        let saved = share.bucket.saved(now);
        let worth = share.bucket.a_second() * REST.as_secs_f64();
        share.resting = saved <= 0.0 || (share.resting && saved < worth);
        if share.resting {
            share.in_line = None;
            return Turn::After(share.bucket.until(worth).max(Duration::from_millis(1)));
        }
        share.used = share.used.max(level - SAVED.as_secs_f64());
        share.in_line = Some(now);
        let used = share.used;
        if self.all.saved(now) <= 0.0 {
            return Turn::After(self.all.until(SLICE.as_secs_f64()).clamp(SLICE / 10, REST));
        }
        let somebody_had_less = self
            .shares
            .iter()
            .any(|(other, share)| share.waits(now) && (share.used, *other) < (used, id));
        if somebody_had_less {
            return Turn::After(SLICE / 10);
        }
        self.level = self.level.max(used);
        self.settle(id, SLICE.as_secs_f64());
        Turn::Now
    }

    /// The plugin ran for this long after [`Turn::Now`]. It pays for all of it,
    /// and the others for a second at most: some calls of the system cannot be
    /// interrupted, and nobody else is to stand still for them.
    pub(crate) fn ran(&mut self, id: u64, took: Duration, now: Instant) {
        self.settle(id, took.as_secs_f64() - SLICE.as_secs_f64());
        self.forgive(now);
    }

    /// The host itself worked for a plugin for this long, with compiling. It
    /// is not made up for beyond a second, or plugins would stand still.
    pub(crate) fn worked(&mut self, took: Duration, now: Instant) {
        self.all.take(took.as_secs_f64());
        self.forgive(now);
    }

    /// Lets all of them together owe no more than a second gives them.
    fn forgive(&mut self, now: Instant) {
        self.all.saved(now);
        self.all
            .owe_at_most(self.all.a_second() * SAVED.as_secs_f64());
    }

    fn settle(&mut self, id: u64, seconds: f64) {
        self.all.take(seconds);
        if let Some(share) = self.shares.get_mut(&id) {
            share.in_line = None;
            share.bucket.take(seconds);
            share.used += seconds;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs whoever may for `length`, a slice at a time on `cores` cores, and
    /// answers how many seconds each has had.
    fn simulate(
        processor: &mut Processor,
        ids: &[u64],
        start: Instant,
        length: Duration,
    ) -> Vec<f64> {
        let mut had = vec![0.0; ids.len()];
        let mut asks_at = vec![start; ids.len()];
        let mut now = start;
        while now < start + length {
            for (index, id) in ids.iter().enumerate() {
                if asks_at[index] > now {
                    continue;
                }
                match processor.ask(*id, now) {
                    Turn::Now => {
                        processor.ran(*id, SLICE, now + SLICE);
                        had[index] += SLICE.as_secs_f64();
                        asks_at[index] = now + SLICE;
                    }
                    Turn::After(wait) => asks_at[index] = now + wait,
                }
            }
            now += SLICE / 10;
        }
        had
    }

    #[test]
    fn a_plugin_has_its_share_and_one_second_saved_up() {
        let start = Instant::now();
        let mut processor = Processor::new(400, start);
        let id = processor.join(25, start);
        let had = simulate(&mut processor, &[id], start, Duration::from_secs(20));
        // A second at once and a quarter of each that passes.
        assert!((5.9..=6.1).contains(&had[0]), "{had:?}");
    }

    #[test]
    fn a_plugin_that_used_up_its_share_waits_for_tenths_of_a_second() {
        let start = Instant::now();
        let mut processor = Processor::new(400, start);
        let id = processor.join(25, start);
        let used_up = start + Duration::from_secs(2);
        let _ = simulate(&mut processor, &[id], start, Duration::from_secs(2));
        let mut waits = Vec::new();
        for step in 0..1000 {
            if let Turn::After(wait) = processor.ask(id, used_up + step * SLICE / 10) {
                waits.push(wait);
            } else {
                processor.ran(id, SLICE, used_up + step * SLICE / 10);
            }
        }
        let longest = waits.iter().max().expect("it waited");
        assert!((90..=150).contains(&longest.as_millis()), "{longest:?}");
    }

    #[test]
    fn a_slice_that_took_longer_is_paid_for() {
        let start = Instant::now();
        let mut processor = Processor::new(400, start);
        let id = processor.join(50, start);
        assert_eq!(processor.ask(id, start), Turn::Now);
        processor.ran(id, Duration::from_secs(3), start + Duration::from_secs(3));
        assert_eq!(
            processor.ask(id, start + Duration::from_secs(3)),
            Turn::After(Duration::from_millis(1100))
        );
    }

    #[test]
    fn all_of_them_share_what_the_machine_gives_by_turns() {
        let start = Instant::now();
        let mut processor = Processor::new(50, start);
        let ids = [100, 100, 100].map(|percent| processor.join(percent, start));
        let had = simulate(&mut processor, &ids, start, Duration::from_secs(30));
        let sum: f64 = had.iter().sum();
        assert!((15.0..=16.0).contains(&sum), "{had:?}");
        for seconds in &had {
            assert!((sum / 3.0 - seconds).abs() < 0.1, "{had:?}");
        }
    }

    #[test]
    fn who_was_idle_does_not_get_the_machine_for_itself() {
        let start = Instant::now();
        let mut processor = Processor::new(50, start);
        let all = [100; 4].map(|percent| processor.join(percent, start));
        let _ = simulate(&mut processor, &all[..1], start, Duration::from_secs(60));
        let later = start + Duration::from_secs(60);
        let had = simulate(&mut processor, &all, later, Duration::from_secs(20));
        // Ten seconds in all: a second for each of those who had none, and the
        // rest for all four.
        assert!((1.5..2.0).contains(&had[0]), "{had:?}");
        for idle in &had[1..] {
            assert!((2.5..3.0).contains(idle), "{had:?}");
        }
    }

    /// Two plugins, the first of which asked at the answered time, when the
    /// machine was about to have time again.
    fn first_in_line(processor: &mut Processor, start: Instant) -> ([u64; 2], Instant) {
        let ids = [100, 100].map(|percent| processor.join(percent, start));
        processor.worked(Duration::from_secs(1), start);
        let asked = start + Duration::from_millis(900);
        assert_ne!(processor.ask(ids[0], asked), Turn::Now);
        (ids, asked)
    }

    #[test]
    fn who_left_the_line_does_not_hold_it_up() {
        let start = Instant::now();
        let mut processor = Processor::new(50, start);
        let ([first, second], asked) = first_in_line(&mut processor, start);
        let later = asked + PLACE_KEPT / 2;
        assert_ne!(processor.ask(second, later), Turn::Now);
        processor.leave(first);
        assert_eq!(processor.ask(second, later), Turn::Now);
    }

    #[test]
    fn who_does_not_come_back_loses_the_place_in_the_line() {
        let start = Instant::now();
        let mut processor = Processor::new(50, start);
        let ([_, second], asked) = first_in_line(&mut processor, start);
        let in_time = asked + PLACE_KEPT - Duration::from_millis(1);
        assert_ne!(processor.ask(second, in_time), Turn::Now);
        assert_eq!(processor.ask(second, asked + PLACE_KEPT), Turn::Now);
    }

    #[test]
    fn one_that_could_not_be_interrupted_does_not_stop_the_others() {
        let start = Instant::now();
        let mut processor = Processor::new(50, start);
        let [long, other] = [50, 100].map(|percent| processor.join(percent, start));
        assert_eq!(processor.ask(long, start), Turn::Now);
        let end = start + Duration::from_secs(60);
        processor.ran(long, Duration::from_secs(60), end);
        assert_ne!(processor.ask(other, end), Turn::Now);
        let soon = end + Duration::from_millis(1100);
        assert_eq!(processor.ask(other, soon), Turn::Now);
        // It pays for all of it itself.
        let not_yet = end + Duration::from_secs(50);
        assert_ne!(processor.ask(long, not_yet), Turn::Now);
        let paid = end + Duration::from_secs(60);
        assert_eq!(processor.ask(long, paid), Turn::Now);
    }

    #[test]
    fn compiling_counts_but_is_not_owed_for_long() {
        let start = Instant::now();
        let mut processor = Processor::new(100, start);
        let id = processor.join(100, start);
        processor.worked(Duration::from_secs(60), start);
        assert_ne!(processor.ask(id, start), Turn::Now);
        assert_eq!(
            processor.ask(id, start + Duration::from_millis(1100)),
            Turn::Now
        );
    }
}
