//! A buffer of the system as a frame of the pipelines, and when it was made.

use objc2_core_media::{CMClock, CMSampleBuffer};
use parties_encdec::backends::video_toolbox::CoreVideoBuffer;
use parties_encdec::{GpuFrame, NativeHandle, PixelBuffer, PixelFormat, Surface, SurfaceLayout};

use crate::clock::now_us;
use crate::source::CapturedFrame;

/// A picture that says it was made longer ago than this, in microseconds,
/// or in the future, has no known time.
const MAX_PLAUSIBLE_LAG_US: i64 = 10_000_000;

/// When `sample` was made, on the pipelines' clock.
pub(in crate::source) fn made_at_us(sample: &CMSampleBuffer) -> Option<i64> {
    // SAFETY: a live sample and the clock of the system, which its times
    // are readings of.
    #[allow(unsafe_code)]
    let lag = unsafe {
        CMClock::host_time_clock().time().seconds() - sample.presentation_time_stamp().seconds()
    };
    let lag = (lag * 1e6) as i64;
    (lag.unsigned_abs() < MAX_PLAUSIBLE_LAG_US.unsigned_abs())
        .then(|| now_us().saturating_sub(lag.max(0)))
}

/// `buffer`, captured now, as a source hands it on.
pub(in crate::source) fn captured(buffer: CoreVideoBuffer) -> CapturedFrame {
    let capture_us = now_us();
    let (width, height) = buffer.size();
    CapturedFrame {
        frame: GpuFrame {
            timestamp: capture_us.saturating_mul(10),
            width,
            height,
            surface: Surface::PixelBuffer(PixelBuffer {
                buffer: NativeHandle::new(buffer),
                layout: SurfaceLayout::uncropped(width, height, PixelFormat::Nv12),
            }),
        },
        capture_us,
    }
}
