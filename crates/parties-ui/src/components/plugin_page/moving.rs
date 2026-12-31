//! What moves by itself between two pages: clocks and bars, by the time of the
//! party.
//!
//! Each says when it will look otherwise ([`Beats::due`]): a clock with its
//! next second, a bar when it is a pixel of the screen longer. The page has
//! one timer, for whichever is first, and none while nobody sees the page or
//! nothing moves. What stands still because it is paused, over, or not begun
//! asks for nothing, or for the moment it begins.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
    },
    components::Stack,
    core::Signal,
    node::Element,
};
use parties_plugin_api::page::{Clock, ProgressValue, Timed};

use super::board::{PageBoard, locked};

/// The time of the party now, in milliseconds since 1970. `None` while it is
/// not known.
pub type PartyTime = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

/// How often a bar moves at most, in milliseconds: 30 times a second, as
/// often as a page can change.
const LEAST_BEAT_MS: u64 = 33;
/// How much is drawn anew at once. There may be two thousand clocks and bars, and
/// all at once they would hold up the window: what is left has the next turn, the
/// longest due first.
const MAX_AT_ONCE: usize = 64;
/// The longest it waits. The clock of the party can be set meanwhile.
const LONGEST_BEAT_MS: u64 = 60_000;
/// When to ask again for a time that is not known.
const TIME_AGAIN_MS: u64 = 1_000;

/// When what moves on a page is to be drawn anew, in the time of the party.
pub(super) struct Beats {
    dues: Mutex<BTreeMap<u64, Due>>,
    /// The first of them that the timer knows of.
    set_for_ms: AtomicU64,
    /// Another one for each time the timer is set.
    turn: Signal<u32>,
}

struct Due {
    at_ms: u64,
    wakes: Signal<u32>,
}

impl Default for Beats {
    fn default() -> Self {
        Self {
            dues: Mutex::default(),
            set_for_ms: AtomicU64::new(u64::MAX),
            turn: Signal::new(0),
        }
    }
}

impl Beats {
    /// What has the number `of` looks otherwise from `at_ms` on, and is woken
    /// then. `None` when it stays as it is.
    pub fn due(&self, of: u64, at_ms: Option<u64>, wakes: &Signal<u32>) {
        let Some(at_ms) = at_ms else {
            locked(&self.dues).remove(&of);
            return;
        };
        let wakes = wakes.clone();
        locked(&self.dues).insert(of, Due { at_ms, wakes });
        if at_ms < self.set_for_ms.load(Ordering::Acquire) {
            self.next_turn();
        }
    }

    /// Wakes all that moves: nobody saw how it went on for a while.
    pub fn wake_all(&self) {
        self.wake_until(u64::MAX, usize::MAX);
    }

    /// How long the timer waits now. `None` when nothing moves.
    fn wait_ms(&self, now_ms: Option<u64>) -> Option<u64> {
        let dues = locked(&self.dues);
        let first = dues.values().map(|due| due.at_ms).min();
        self.set_for_ms
            .store(first.unwrap_or(u64::MAX), Ordering::Release);
        let wait = |now| {
            first.map(|first| {
                first
                    .saturating_sub(now)
                    .clamp(LEAST_BEAT_MS, LONGEST_BEAT_MS)
            })
        };
        match now_ms {
            Some(now) => wait(now),
            None => first.map(|_| TIME_AGAIN_MS),
        }
    }

    fn rang(&self, now_ms: Option<u64>) {
        if let Some(now) = now_ms {
            self.wake_until(now, MAX_AT_ONCE);
        }
        self.next_turn();
    }

    fn next_turn(&self) {
        self.turn.update(|turn| *turn = turn.wrapping_add(1));
    }

    /// Wakes what is due until then, at most so many. Each says anew when it is
    /// due again.
    fn wake_until(&self, until_ms: u64, most: usize) {
        let mut dues = locked(&self.dues);
        let due = dues.iter().filter(|(_, due)| due.at_ms <= until_ms);
        let mut due: Vec<_> = due.map(|(of, due)| (due.at_ms, *of)).collect();
        due.sort_unstable();
        due.truncate(most);
        let woken = due.into_iter().filter_map(|(_, of)| dues.remove(&of));
        let woken: Vec<_> = woken.map(|due| due.wakes).collect();
        drop(dues);
        for wakes in woken {
            wakes.update(|count| *count = count.wrapping_add(1));
        }
    }
}

/// Holds the timer of a page.
pub(super) struct Heart;

impl Component for Heart {
    type Props = PageBoard;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let board = ctx.props::<PageBoard>().clone();
        let beats = &board.board().beats;
        let turn = beats.turn.get();
        let wait_ms = if board.is_seen() {
            beats.wait_ms(board.now_ms())
        } else {
            None
        };
        let timer = wait_ms.map(|wait_ms| {
            let props = BeatProps { board, wait_ms };
            Element::component_keyed::<Beat>(turn.to_string(), props)
        });
        Stack::new()
            .size(0.0, 0.0)
            .pointer_events_none()
            .with_children(timer)
    }
}

#[derive(Clone, PartialEq)]
struct BeatProps {
    board: PageBoard,
    wait_ms: u64,
}

/// One wait. The toolkit keeps a timer for as long as what made it is there,
/// so each is a thing of its own.
struct Beat {
    _timer: Timeout,
}

impl Component for Beat {
    type Props = BeatProps;

    fn create(ctx: &mut Ctx) -> Self {
        let BeatProps { board, wait_ms } = ctx.props::<BeatProps>().clone();
        let wait = Duration::from_millis(wait_ms);
        let timer = ctx.create_timeout(wait, move || {
            board.board().beats.rang(board.now_ms());
        });
        timer.start();
        Self { _timer: timer }
    }

    fn render(&self, _ctx: &mut Ctx) -> impl Into<Element> {
        Stack::new().size(0.0, 0.0)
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
