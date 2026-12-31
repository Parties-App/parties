//! All of it under a stopped clock: the steady clock moves when a test says so.

use proptest::prelude::*;
use tokio::time::{advance, pause};

use super::*;

/// The first of January 2026.
const START: u64 = 1_767_225_600_000;

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[tokio::test(start_paused = true)]
async fn it_shows_what_the_server_said_with_half_the_round_trip_and_goes_on() {
    let clock = PartyClock::default();
    assert_eq!(clock.now_ms(), None);
    clock.heard(START, ms(60));
    assert_eq!(clock.now_ms(), Some(START + 30));
    advance(ms(1234)).await;
    assert_eq!(clock.now_ms(), Some(START + 30 + 1234));
    // Every copy is the same clock.
    let copy = clock.clone();
    copy.heard(START + 5000, ms(60));
    assert_eq!(clock.now_ms(), copy.now_ms());
    assert_eq!(clock, copy);
    assert_ne!(clock, PartyClock::default());
}

/// A time that was held up on its way is too early, and moves nothing. Nor does
/// a round trip that was long for a while.
#[tokio::test(start_paused = true)]
async fn a_time_that_was_held_up_and_a_long_round_trip_move_nothing() {
    let clock = PartyClock::default();
    clock.heard(START, ms(20));
    advance(ms(10_000)).await;
    let right = START + 10 + 10_000;
    clock.heard(START + 9_000, ms(20));
    assert_eq!(clock.now_ms(), Some(right));
    clock.heard(START + 10_000, ms(4_000));
    assert_eq!(clock.now_ms(), Some(right));
    // One that says more is right.
    clock.heard(START + 10_050, ms(20));
    assert_eq!(clock.now_ms(), Some(right + 50));
}

/// The path is another one now, or the clocks run apart: after so many times
/// what was said before no longer counts, and the clock stands until the server
/// has caught up.
#[tokio::test(start_paused = true)]
async fn it_never_runs_backwards_and_follows_all_the_same() {
    let clock = PartyClock::default();
    clock.heard(START + 1_000, ms(0));
    assert_eq!(clock.now_ms(), Some(START + 1_000));
    for _ in 1..PARTY_TIMES_KEPT {
        clock.heard(START, ms(0));
        advance(ms(1)).await;
        clock.heard(START + 1, ms(0));
        advance(ms(1)).await;
    }
    // The last times say so many milliseconds after the start.
    let after = 2 * (PARTY_TIMES_KEPT as u64 - 1);
    clock.heard(START + after, ms(0));
    assert_eq!(clock.now_ms(), Some(START + 1_000));
    advance(ms(1_000 - after)).await;
    assert_eq!(clock.now_ms(), Some(START + 1_000));
    advance(ms(7)).await;
    assert_eq!(clock.now_ms(), Some(START + 1_007));
}

/// What another connection said does not count: the server may have begun anew.
#[tokio::test(start_paused = true)]
async fn a_new_connection_begins_anew_and_never_goes_back() {
    let clock = PartyClock::default();
    clock.heard(START, ms(0));
    assert_eq!(clock.now_ms(), Some(START));
    clock.begins(START - 500, ms(0));
    assert_eq!(clock.now_ms(), Some(START));
    advance(ms(500)).await;
    assert_eq!(clock.now_ms(), Some(START));
    advance(ms(1)).await;
    assert_eq!(clock.now_ms(), Some(START + 1));
    // A server that says nothing leaves the clock as it is.
    clock.begins(0, ms(0));
    clock.begins(MAX_PARTY_TIME_MS + 1, ms(0));
    assert_eq!(clock.now_ms(), Some(START + 1));
}

#[tokio::test(start_paused = true)]
async fn a_time_that_is_none_is_passed_over() {
    let clock = PartyClock::default();
    for none in [0, MAX_PARTY_TIME_MS + 1, u64::MAX] {
        clock.heard(none, ms(10));
        assert_eq!(clock.now_ms(), None, "{none}");
    }
    clock.heard(MAX_PARTY_TIME_MS, Duration::MAX);
    assert!(clock.now_ms().is_some());
}

proptest! {
    /// Whatever a server says and whenever, over whatever round trip: what is
    /// shown never goes back, and only so many times are kept.
    #[test]
    fn whatever_the_server_says_it_never_goes_back(
        told in prop::collection::vec((any::<u64>(), any::<u64>(), 0..100_000_u64, any::<bool>()), 1..60)
    ) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build();
        runtime.expect("a runtime").block_on(async {
            pause();
            let clock = PartyClock::default();
            let mut shown = None;
            for (time, round_trip, passed, is_new) in told {
                // Many of them near each other, and some of them anything.
                let time = if time % 3 == 0 { time } else { START + time % 100_000 };
                if is_new {
                    clock.begins(time, ms(round_trip));
                } else {
                    clock.heard(time, ms(round_trip));
                }
                advance(ms(passed)).await;
                let now = clock.now_ms();
                assert!(now >= shown, "{now:?} after {shown:?}");
                assert!(clock.told().times.len() <= PARTY_TIMES_KEPT);
                shown = now;
            }
        });
    }
}
