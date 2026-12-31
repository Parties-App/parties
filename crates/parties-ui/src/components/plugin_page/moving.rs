//! What is drawn anew between two pages: clocks and bars, by the time of the
//! party, and what something else than a page said it of, a picture that came
//! or a member who speaks.
//!
//! What moves says when it will look otherwise ([`Beats::moves`]): a clock with
//! its next second, a bar when it is a pixel of the screen longer. What stands
//! still because it is paused or over asks for nothing, or for the moment it
//! begins. All of it is drawn in the turns of the page ([`super::turns`]), and
//! at most so many at once.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use parties_plugin_api::page::{Clock, ProgressValue, Timed};

use super::board::locked;

/// The time of the party now, in milliseconds since 1970. `None` while it is
/// not known.
pub type PartyTime = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

/// How often what moves is drawn at most: 30 times a second, as often as a
/// page can change.
const LEAST_BEAT: Duration = Duration::from_millis(33);
/// How much is drawn anew at once. There may be two thousand clocks, bars and
/// members, and all at once they would hold up the window: what is left has the
/// next turn, what was drawn longest ago first.
pub(super) const MAX_AT_ONCE: usize = 64;
/// The longest it waits. The clock of the party can be set meanwhile.
const LONGEST_BEAT: Duration = Duration::from_secs(60);
/// When to ask again for a time that is not known.
const TIME_AGAIN: Duration = Duration::from_secs(1);

/// What is to be drawn anew though no page says so, by the keys of its nodes.
#[derive(Default)]
pub(super) struct Beats(Mutex<Dues>);

#[derive(Default)]
struct Dues {
    all: HashMap<Arc<str>, Due>,
    /// How many there were, so that each knows which were before it.
    count: u64,
    /// When something that moves was drawn last.
    beat: Option<Instant>,
}

struct Due {
    number: u64,
    when: When,
}

enum When {
    /// In the next turn.
    Next,
    /// As soon as the time of the party is known.
    TimeKnown,
    /// It was drawn at one time of the party, and looks otherwise from another
    /// on. When the time is set back it does at once.
    From { drawn_ms: u64, at_ms: u64 },
}

impl When {
    /// How long it is until then. `None` while the time is not known.
    fn wait(&self, now_ms: Option<u64>) -> Option<Duration> {
        match (self, now_ms) {
            (Self::Next, _) | (Self::TimeKnown, Some(_)) => Some(Duration::ZERO),
            (Self::TimeKnown | Self::From { .. }, None) => None,
            (Self::From { drawn_ms, at_ms }, Some(now)) => {
                let is_back = now < *drawn_ms;
                let wait = if is_back {
                    0
                } else {
                    at_ms.saturating_sub(now)
                };
                Some(Duration::from_millis(wait))
            }
        }
    }
}

impl Beats {
    /// What has this key was drawn at `drawn_ms` of the party, or without its
    /// time, and looks otherwise from `until_ms` on.
    pub fn moves(&self, key: &Arc<str>, drawn_ms: Option<u64>, until_ms: Option<u64>) {
        let when = match drawn_ms {
            None => When::TimeKnown,
            Some(drawn_ms) => When::From {
                drawn_ms,
                // What is over is not when the time is set back.
                at_ms: until_ms.unwrap_or(u64::MAX),
            },
        };
        locked(&self.0).put(Arc::clone(key), when);
    }

    /// It was drawn and stays as it is.
    pub fn stays(&self, key: &str) {
        locked(&self.0).all.remove(key);
    }

    /// These are to be drawn anew as soon as there is a turn.
    pub fn draw_next(&self, keys: impl IntoIterator<Item = Arc<str>>) {
        let mut dues = locked(&self.0);
        for key in keys {
            let waits = dues.all.get(&key);
            if !waits.is_some_and(|due| matches!(due.when, When::Next)) {
                dues.put(key, When::Next);
            }
        }
    }

    /// Lets go of what is not on the page any more.
    pub fn keep(&self, is_there: impl Fn(&str) -> bool) {
        locked(&self.0).all.retain(|key, _| is_there(key));
    }

    /// How long it is until something is to be drawn. `None` when nothing is.
    pub fn wait(&self, now_ms: Option<u64>, now: Instant) -> Option<Duration> {
        let dues = locked(&self.0);
        let mut first: Option<Duration> = None;
        for due in dues.all.values() {
            if matches!(due.when, When::Next) {
                return Some(Duration::ZERO);
            }
            let wait = due.when.wait(now_ms).unwrap_or(TIME_AGAIN);
            first = Some(first.map_or(wait, |first| first.min(wait)));
        }
        let of_a_beat = dues.beat.map_or(Duration::ZERO, |beat| {
            LEAST_BEAT.saturating_sub(now.saturating_duration_since(beat))
        });
        first.map(|first| first.min(LONGEST_BEAT).max(of_a_beat))
    }

    /// What is to be drawn now, at most [`MAX_AT_ONCE`]. What moves says anew
    /// when it is due again.
    pub fn turn(&self, now_ms: Option<u64>, now: Instant) -> Vec<Arc<str>> {
        let mut dues = locked(&self.0);
        let is_due = |due: &Due| due.when.wait(now_ms) == Some(Duration::ZERO);
        let due = dues.all.iter().filter(|(_, due)| is_due(due));
        let mut due: Vec<_> = due
            .map(|(key, due)| (due.number, Arc::clone(key)))
            .collect();
        due.sort_unstable();
        due.truncate(MAX_AT_ONCE);
        let mut has_moved = false;
        let turn = due.into_iter().map(|(_, key)| {
            let due = dues.all.remove(&key);
            has_moved |= due.is_some_and(|due| !matches!(due.when, When::Next));
            key
        });
        let turn = turn.collect();
        if has_moved {
            dues.beat = Some(now);
        }
        turn
    }
}

impl Dues {
    fn put(&mut self, key: Arc<str>, when: When) {
        self.count += 1;
        let number = self.count;
        self.all.insert(key, Due { number, when });
    }
}

/// How something that moves looks now, and when it will look otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Now<T> {
    pub is: T,
    pub until_ms: Option<u64>,
}

/// The seconds a clock shows. One that counts down shows 0:00 when its time
/// has come and not a second before.
pub(super) fn seconds_of(clock: &Clock, now_ms: u64) -> Now<u64> {
    let target = clock.target_ms;
    if clock.up {
        let seconds = now_ms.saturating_sub(target) / 1_000;
        let next = seconds.saturating_add(1).saturating_mul(1_000);
        return Now {
            is: seconds,
            until_ms: Some(target.saturating_add(next)),
        };
    }
    let seconds = target.saturating_sub(now_ms).div_ceil(1_000);
    let next = seconds.checked_sub(1);
    Now {
        is: seconds,
        until_ms: next.map(|next| target.saturating_sub(next.saturating_mul(1_000))),
    }
}

/// `0:07`, `12:40`, `1:02:03`.
pub(super) fn written(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// How much of something is full, from 0 to 1, when it is `pixels` of the
/// screen long. `None` for a time that is not known.
pub(super) fn share_of(
    value: &ProgressValue,
    now_ms: Option<u64>,
    pixels: f32,
) -> Option<Now<f32>> {
    match value {
        ProgressValue::Fixed(share) => Some(Now {
            is: *share,
            until_ms: None,
        }),
        ProgressValue::Timed(timed) => passed(timed, now_ms, pixels),
        ProgressValue::Left(timed) => passed(timed, now_ms, pixels).map(|now| Now {
            is: 1.0 - now.is,
            ..now
        }),
    }
}

/// Whether how full it is goes by the time.
pub(super) fn moves(value: &ProgressValue) -> bool {
    match value {
        ProgressValue::Fixed(_) => false,
        ProgressValue::Timed(timed) | ProgressValue::Left(timed) => timed.paused_at_ms.is_none(),
    }
}

fn passed(timed: &Timed, now_ms: Option<u64>, pixels: f32) -> Option<Now<f32>> {
    let is_paused = timed.paused_at_ms.is_some();
    let now = timed.paused_at_ms.or(now_ms)?;
    let all = timed.end_ms.saturating_sub(timed.start_ms);
    let gone = now.saturating_sub(timed.start_ms).min(all);
    let share = if all == 0 {
        1.0
    } else {
        gone as f64 / all as f64
    };
    let of_a_pixel = (all as f64 / f64::from(pixels.max(1.0))) as u64;
    let next = match now {
        _ if is_paused || gone == all => None,
        now if now < timed.start_ms => Some(timed.start_ms),
        now => Some(now.saturating_add(of_a_pixel.max(1)).min(timed.end_ms)),
    };
    Some(Now {
        is: share as f32,
        until_ms: next,
    })
}
