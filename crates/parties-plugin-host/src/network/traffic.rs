//! The bytes that go in and out, of one plugin and of all of them.
//!
//! They are taken before they are read or written, and what was not needed
//! goes back. Whoever finds too few waits: then the sender on the other side
//! is held back by the window of its connection.

use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::time::{Sleep, sleep};

use crate::bucket::Bucket;
use crate::limits::{NETWORK_STEP, PLUGIN_IN_MBIT, PLUGIN_OUT_MBIT, TRAFFIC_SAVED};

/// Which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    In,
    Out,
}

/// What may go each way.
#[derive(Debug)]
struct Line {
    inward: Mutex<Bucket>,
    outward: Mutex<Bucket>,
}

impl Line {
    fn new(in_mbit: u32, out_mbit: u32, now: Instant) -> Self {
        let bucket = |mbit: u32| {
            // A line that lets nothing through would hold everybody forever.
            let a_second = f64::from(mbit.max(1)) * 1_000_000.0 / 8.0;
            let most = a_second * TRAFFIC_SAVED.as_secs_f64();
            Mutex::new(Bucket::new(a_second, most, now))
        };
        Self {
            inward: bucket(in_mbit),
            outward: bucket(out_mbit),
        }
    }

    fn with<T>(&self, direction: Direction, change: impl FnOnce(&mut Bucket) -> T) -> T {
        let bucket = match direction {
            Direction::In => &self.inward,
            Direction::Out => &self.outward,
        };
        change(&mut bucket.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What all plugins together send and receive.
#[derive(Debug)]
pub(crate) struct AllTraffic(Line);

impl AllTraffic {
    pub(crate) fn new(in_mbit: u32, out_mbit: u32, now: Instant) -> Self {
        Self(Line::new(in_mbit, out_mbit, now))
    }
}

/// What one plugin does.
#[derive(Debug)]
pub(crate) struct Traffic {
    own: Line,
    all: Arc<AllTraffic>,
}

impl Traffic {
    pub(crate) fn new(all: Arc<AllTraffic>, now: Instant) -> Self {
        Self {
            own: Line::new(PLUGIN_IN_MBIT, PLUGIN_OUT_MBIT, now),
            all,
        }
    }

    /// Takes up to so many bytes, of the plugin and of all of them. Without
    /// room it takes nothing and says how long to wait.
    pub(crate) fn take(
        &self,
        direction: Direction,
        wanted: usize,
        now: Instant,
    ) -> Result<usize, Duration> {
        let wanted = wanted.min(NETWORK_STEP);
        self.has(direction, wanted, now)?;
        self.count(direction, wanted as f64);
        Ok(wanted)
    }

    /// Puts back what was taken and not needed.
    pub(crate) fn give_back(&self, direction: Direction, bytes: usize) {
        self.count(direction, -(bytes as f64));
    }

    /// Whether so many bytes may go now, or else how long to wait.
    ///
    /// The lock of all is held only here and in [`count`](Self::count): two
    /// plugins that ask in the same moment may both be let through, and what
    /// they take beyond what is there is owed by all.
    fn has(&self, direction: Direction, bytes: usize, now: Instant) -> Result<(), Duration> {
        let missing = |line: &Line| {
            line.with(direction, |bucket| {
                bucket.saved(now);
                bucket.until(bytes as f64)
            })
        };
        let wait = missing(&self.own).max(missing(&self.all.0));
        if wait.is_zero() { Ok(()) } else { Err(wait) }
    }

    fn count(&self, direction: Direction, bytes: f64) {
        self.own.with(direction, |bucket| bucket.take(bytes));
        self.all.0.with(direction, |bucket| bucket.take(bytes));
    }

    /// Waits until so many bytes may go, and takes them.
    pub(crate) async fn wait(&self, direction: Direction, bytes: usize) {
        while let Err(wait) = self.take(direction, bytes, Instant::now()) {
            sleep(wait).await;
        }
    }

    /// Waits until a whole step may go. It takes nothing.
    pub(crate) async fn open(&self, direction: Direction) {
        while let Err(wait) = self.has(direction, NETWORK_STEP, Instant::now()) {
            sleep(wait).await;
        }
    }
}

/// Where the bytes of one stream wait for their turn.
pub(crate) struct Gate {
    traffic: Arc<Traffic>,
    direction: Direction,
    waiting: Option<Pin<Box<Sleep>>>,
}

impl Gate {
    pub(crate) fn new(traffic: Arc<Traffic>, direction: Direction) -> Self {
        Self {
            traffic,
            direction,
            waiting: None,
        }
    }

    /// Takes up to so many bytes when there is room.
    pub(crate) fn poll_take(&mut self, context: &mut Context<'_>, wanted: usize) -> Poll<usize> {
        self.poll(context, |traffic, direction| {
            traffic.take(direction, wanted, Instant::now())
        })
    }

    /// Ready when a whole step may go. It takes nothing.
    pub(crate) fn poll_open(&mut self, context: &mut Context<'_>) -> Poll<()> {
        self.poll(context, |traffic, direction| {
            traffic.has(direction, NETWORK_STEP, Instant::now())
        })
    }

    /// Whether whoever asked last waits for the line.
    pub(crate) fn is_closed(&self) -> bool {
        self.waiting.is_some()
    }

    pub(crate) fn give_back(&self, bytes: usize) {
        self.traffic.give_back(self.direction, bytes);
    }

    fn poll<T>(
        &mut self,
        context: &mut Context<'_>,
        ask: impl Fn(&Traffic, Direction) -> Result<T, Duration>,
    ) -> Poll<T> {
        loop {
            if let Some(waiting) = &mut self.waiting {
                std::task::ready!(waiting.as_mut().poll(context));
                self.waiting = None;
            }
            match ask(&self.traffic, self.direction) {
                Ok(answer) => return Poll::Ready(answer),
                Err(wait) => self.waiting = Some(Box::pin(sleep(wait))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MBIT: usize = 1_000_000 / 8;

    /// How much goes through in so many seconds, for somebody who always
    /// wants a whole step.
    fn through(traffic: &Traffic, direction: Direction, start: Instant, seconds: u64) -> usize {
        let (mut now, mut taken) = (start, 0);
        while now < start + Duration::from_secs(seconds) {
            match traffic.take(direction, usize::MAX, now) {
                Ok(bytes) => taken += bytes,
                Err(wait) => now += wait,
            }
        }
        taken
    }

    fn within(taken: usize, mbit: u32, seconds: usize) {
        let given = mbit as usize * MBIT * seconds;
        let most = given + mbit as usize * MBIT / 4 + NETWORK_STEP;
        assert!(
            (given * 9 / 10..=most).contains(&taken),
            "{taken} of {given}"
        );
    }

    #[test]
    fn a_plugin_has_its_own_line_each_way() {
        let start = Instant::now();
        let traffic = Traffic::new(Arc::new(AllTraffic::new(1000, 1000, start)), start);
        within(
            through(&traffic, Direction::In, start, 10),
            PLUGIN_IN_MBIT,
            10,
        );
        within(
            through(&traffic, Direction::Out, start, 10),
            PLUGIN_OUT_MBIT,
            10,
        );
    }

    #[test]
    fn all_of_them_share_one() {
        let start = Instant::now();
        let all = Arc::new(AllTraffic::new(20, 1, start));
        let plugins: Vec<_> = (0..3)
            .map(|_| Traffic::new(Arc::clone(&all), start))
            .collect();
        let (mut now, mut taken) = (start, 0);
        while now < start + Duration::from_secs(10) {
            let mut shortest = Duration::MAX;
            for plugin in &plugins {
                match plugin.take(Direction::In, usize::MAX, now) {
                    Ok(bytes) => {
                        taken += bytes;
                        shortest = Duration::ZERO;
                    }
                    Err(wait) => shortest = shortest.min(wait),
                }
            }
            now += shortest;
        }
        within(taken, 20, 10);
        // A line smaller than a step goes on as well.
        within(through(&plugins[0], Direction::Out, start, 10), 1, 10);
    }

    #[test]
    fn what_was_not_needed_goes_back() {
        let start = Instant::now();
        let traffic = Traffic::new(Arc::new(AllTraffic::new(1, 1, start)), start);
        for _ in 0..1000 {
            let taken = traffic.take(Direction::In, 1000, start).expect("room");
            traffic.give_back(Direction::In, taken);
        }
        // And no more than that.
        traffic.give_back(Direction::In, usize::MAX / 2);
        let mut taken = 0;
        while let Ok(bytes) = traffic.take(Direction::In, 1000, start) {
            taken += bytes;
        }
        assert!(taken <= MBIT / 4, "{taken}");
    }
}
