//! A frame that is sent again, because the source stands still.

use parties_encdec::Surface;

use crate::source::CapturedFrame;

/// `frame` as a picture of `now_us`: the source gave nothing newer since
/// it was captured, so it is what the source shows now. Its times move on
/// by as long as it waited, in the units of each (the timestamp of a frame
/// counts 100 ns).
pub(super) fn picture_of(mut frame: CapturedFrame, now_us: i64) -> CapturedFrame {
    let waited = now_us.saturating_sub(frame.capture_us).max(0);
    frame.capture_us = frame.capture_us.saturating_add(waited);
    frame.frame.timestamp = frame
        .frame
        .timestamp
        .saturating_add(waited.saturating_mul(10));
    frame
}

/// Whether a captured frame can be kept to be sent again: one on the
/// graphics card is a counted handle, one in memory would be copied whole
/// for every frame captured.
pub(super) const fn can_repeat(frame: &CapturedFrame) -> bool {
    !matches!(frame.frame.surface, Surface::I420(_) | Surface::Nv12(_))
}
