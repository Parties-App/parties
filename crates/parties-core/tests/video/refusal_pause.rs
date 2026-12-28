//! The pause a viewer sees after the server refused a frame of a share.
//!
//! It is read from the pictures themselves, their numbers and the times
//! they were captured, and not from when a test looked: a busy machine
//! lets a test look late, and the pause may be over by then.

use core::time::Duration;
use std::sync::Arc;

use parties_core::VideoFrames;
use parties_core::video::DisplayFrame;
use parties_media::video_seq_distance;
use parties_proto::v2::FramesRefused;
use tokio::sync::mpsc::{self, Receiver};

/// The pictures that wait for a test to read them: what a share of 30
/// frames a second shows in the three steps ([`crate::support::STEP`]) a
/// test waits for its first pictures, for a refusal and for its event. The
/// watcher waits when there are more, and misses pictures.
const PICTURES_KEPT: usize = 3 * 10 * 30;

/// How long after the test had the event of a refusal the pause may begin.
/// The share hears of it by the same event and may show a keyframe before
/// it does; the pause of a second refusal begins well over a second later.
const BEGINS_WITHIN_MS: u32 = 500;

/// A pause between two pictures shown one after the other.
pub struct Pause {
    /// How far apart they were captured.
    pub length: Duration,
    /// The second of them.
    pub resumed: Arc<DisplayFrame>,
}

/// The pictures a slot shows from [`Shown::watch`] on, in order.
pub struct Shown(Receiver<Arc<DisplayFrame>>);

impl Shown {
    /// Watches the slot of a stream until this is dropped. To be called as
    /// soon as the stream is watched: on a busy machine the refusal comes,
    /// and its pause is over, while a test does something else first.
    pub fn watch(frames: &VideoFrames) -> Self {
        let slot = Arc::clone(frames.received().expect("a watched stream"));
        let (show, shown) = mpsc::channel(PICTURES_KEPT);
        tokio::spawn(async move {
            let mut seen = slot.generation();
            while !show.is_closed() {
                if let Some((generation, frame)) = slot.newer_than(seen) {
                    seen = generation;
                    // Fails when the test reads no more pictures.
                    let _ = show.send(frame).await;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        });
        Self(shown)
    }

    /// The pause of `least` or more that a refusal made, of which the test
    /// was told at `told_ms` ([`parties_video::clock::wire_ms`]); or, as
    /// soon as it can no longer come, the longest gap there was instead.
    pub async fn pause_after(
        mut self,
        refused: &FramesRefused,
        told_ms: u32,
        least: Duration,
    ) -> Result<Pause, Duration> {
        let mut search = Search::new(refused, told_ms, least);
        let mut before = self.next().await;
        loop {
            let resumed = self.next().await;
            match search.step(at(&before), at(&resumed)) {
                Found::Nothing => before = resumed,
                Found::Pause(length) => return Ok(Pause { length, resumed }),
                Found::TooLate(longest) => return Err(longest),
            }
        }
    }

    async fn next(&mut self) -> Arc<DisplayFrame> {
        self.0.recv().await.expect("the slot is watched")
    }
}

/// The number of a picture and when it was captured, in the milliseconds
/// of the wire.
type At = (u32, u32);

fn at(frame: &DisplayFrame) -> At {
    (frame.frame_seq, frame.capture_ts_ms)
}

#[derive(Debug, PartialEq, Eq)]
enum Found {
    Nothing,
    Pause(Duration),
    /// The pictures went on without the pause: the longest gap.
    TooLate(Duration),
}

/// Looks for the pause of one refusal among the gaps between pictures.
struct Search {
    refused_seq: u32,
    begins_by_ms: u32,
    least: Duration,
    longest: Duration,
}

impl Search {
    /// The event names the newest of the frames it tells of. The first
    /// refusal of a track is told alone, so that is the refused frame,
    /// however late the event comes. Only a server that could not hand the
    /// event over at once adds the frames it refused meanwhile: as many
    /// numbers back is the first of them, or a later one if some passed.
    fn new(refused: &FramesRefused, told_ms: u32, least: Duration) -> Self {
        Self {
            refused_seq: refused
                .last_frame_seq
                .wrapping_sub(refused.count.saturating_sub(1)),
            begins_by_ms: told_ms.wrapping_add(BEGINS_WITHIN_MS),
            least,
            longest: Duration::ZERO,
        }
    }

    /// Two pictures were shown one after the other.
    fn step(&mut self, (_, before_ms): At, (seq, at_ms): At) -> Found {
        if video_seq_distance(seq, self.refused_seq) <= 0 {
            // A gap from before the refusal is the machine's own.
            return Found::Nothing;
        }
        if before_ms.wrapping_sub(self.begins_by_ms).cast_signed() > 0 {
            return Found::TooLate(self.longest);
        }
        let gap = Duration::from_millis(u64::from(at_ms.wrapping_sub(before_ms)));
        if gap >= self.least {
            return Found::Pause(gap);
        }
        self.longest = self.longest.max(gap);
        Found::Nothing
    }
}

/// What the pictures of a share give whose frame 10 was refused, told at
/// 1000 ms, when a pause has to last 900 ms.
#[cfg(test)]
fn found(shown: &[At]) -> Found {
    found_after(1, 10, shown)
}

/// [`found`] after an event that tells of `count` frames up to
/// `last_frame_seq`.
#[cfg(test)]
fn found_after(count: u32, last_frame_seq: u32, shown: &[At]) -> Found {
    let refused = FramesRefused {
        count,
        last_frame_seq,
        ..FramesRefused::default()
    };
    let mut search = Search::new(&refused, 1_000, Duration::from_millis(900));
    shown
        .windows(2)
        .map(|pair| search.step(pair[0], pair[1]))
        .find(|found| *found != Found::Nothing)
        .unwrap_or(Found::Nothing)
}

#[test]
fn the_pause_of_a_refusal_is_the_first_long_gap_after_the_refused_frame() {
    let pause = |ms| Found::Pause(Duration::from_millis(ms));
    // The gap around the refused frame, whenever the test was told of it:
    // here only after the pictures went on.
    assert_eq!(found(&[(8, 0), (9, 33), (12, 940)]), pause(907));
    // A machine that stopped before the refusal made another gap.
    assert_eq!(found(&[(8, 0), (9, 950), (12, 2_000)]), pause(1_050));
    // A keyframe passed before the share was told.
    let told_late = [(9, 950), (12, 1_000), (13, 2_050)];
    assert_eq!(found(&told_late), pause(1_050));
}

#[test]
fn a_pause_that_is_too_short_is_not_made_up_for_by_a_later_one() {
    let short = [(9, 950), (12, 1_483), (13, 1_516), (14, 1_550), (20, 3_000)];
    assert_eq!(found(&short), Found::TooLate(Duration::from_millis(533)));
}

#[test]
fn an_event_of_several_frames_tells_of_the_first_of_them() {
    // The numbers start again at zero: the last one, 0 and 1 were refused.
    let shown = [(u32::MAX - 2, 0), (u32::MAX - 1, 950), (2, 2_000)];
    let pause = Found::Pause(Duration::from_millis(1_050));
    assert_eq!(found_after(3, 1, &shown), pause);
}
