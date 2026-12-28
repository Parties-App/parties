//! Keeps a picture that leaves the canvas under those that stay
//! ([`Below`]).
//!
//! The toolkit draws what is in a stack in the order of its children, and
//! keeps a child that leaves at the number it had among them. The ones that
//! stay may be drawn before it by then, and it would fade over them. So as many
//! empty places stand before them as put them behind that number.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use lurq::components::Stack;

use crate::model::StreamName;

/// How long after the last picture went nothing of it is drawn any more: its
/// bar takes longest to fade.
const GONE_AFTER: Duration = Duration::from_secs(1);

/// The most places there are. Whoever takes off so many pictures in one moment
/// sees the last of them fade over the others.
const MOST_PLACES: usize = 128;

/// The empty places before the pictures of a canvas.
#[derive(Default)]
pub(super) struct Below(Mutex<Places>);

#[derive(Default)]
struct Places {
    drawn: Vec<StreamName>,
    count: usize,
    /// How many pictures left and may still be there, and when the last did.
    leaving: usize,
    left: Option<Instant>,
}

impl Below {
    /// The places before the pictures of `streams`, which are drawn at `now`.
    pub(super) fn places(&self, streams: &[StreamName], now: Instant) -> Vec<Stack> {
        let mut places = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (0..places.follow(streams, now))
            .map(|place| {
                Stack::new()
                    .key(format!("stream-below-{place}"))
                    .absolute(0.0, 0.0, 0.0, 0.0)
            })
            .collect()
    }
}

impl Places {
    fn follow(&mut self, streams: &[StreamName], now: Instant) -> usize {
        let over = |left: Instant| now.saturating_duration_since(left) > GONE_AFTER;
        if self.left.is_some_and(over) {
            (self.count, self.leaving, self.left) = (0, 0, None);
        }
        let gone = self.drawn.iter().filter(|name| !streams.contains(name));
        let gone = gone.count();
        if gone > 0 {
            // The highest number one of them can have had: behind the stops of
            // the keyboard, the places, the pictures and those that leave.
            let before = 1 + self.count + self.leaving + self.drawn.len();
            self.count = before.min(MOST_PLACES);
            self.leaving += gone;
            self.left = Some(now);
        }
        self.drawn = streams.to_vec();
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{StreamSource, UserId};

    fn streams(count: u64) -> Vec<StreamName> {
        let names = (0..count).map(|user| (UserId(user), StreamSource::Screen));
        names.collect()
    }

    #[test]
    fn places_come_with_what_leaves_and_go_once_it_is_gone() {
        let (mut places, start) = (Places::default(), Instant::now());
        assert_eq!(places.follow(&streams(3), start), 0);
        // Behind any number one of the three can have had.
        assert!(places.follow(&streams(2), start) >= 3);
        let kept = places.follow(&streams(2), start + GONE_AFTER);
        assert!(kept >= 3, "it may still be there");
        let later = start + GONE_AFTER + Duration::from_millis(1);
        assert_eq!(places.follow(&streams(2), later), 0);
    }

    #[test]
    fn there_is_an_end_to_the_places() {
        let (mut places, now) = (Places::default(), Instant::now());
        for _ in 0..100 {
            places.follow(&streams(8), now);
            assert!(places.follow(&[], now) <= MOST_PLACES);
        }
    }
}
