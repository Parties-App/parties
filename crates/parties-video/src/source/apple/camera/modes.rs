//! The modes a camera offers: what the system calls a format, with each
//! range of rates it has.

use objc2::rc::Retained;
use objc2_av_foundation::{AVCaptureDevice, AVCaptureDeviceFormat, AVFrameRateRange};
use objc2_core_media::CMVideoFormatDescriptionGetDimensions;

use crate::limits::MAX_CAMERA_MODES;
use crate::source::camera_format::{CameraMode, CameraPixelFormat};

/// A rate of a mode is kept in thousandths of a frame a second.
const RATE_DEN: u32 = 1_000;

/// A mode, and what it is set with.
pub(super) struct Mode {
    pub(super) mode: CameraMode,
    pub(super) format: Retained<AVCaptureDeviceFormat>,
    pub(super) range: Retained<AVFrameRateRange>,
}

/// The modes of `device`, at most [`MAX_CAMERA_MODES`]: each size at the
/// highest of each of its ranges of rates.
pub(super) fn modes(device: &AVCaptureDevice) -> Vec<Mode> {
    // SAFETY: getters without arguments.
    #[allow(unsafe_code)]
    let formats = unsafe { device.formats() }.to_vec();
    formats
        .into_iter()
        .flat_map(|format| {
            // SAFETY: getters of a live format and of its description.
            #[allow(unsafe_code)]
            let (size, kind, ranges) = unsafe {
                let description = format.formatDescription();
                (
                    CMVideoFormatDescriptionGetDimensions(&description),
                    description.media_sub_type(),
                    format.videoSupportedFrameRateRanges().to_vec(),
                )
            };
            ranges.into_iter().map(move |range| {
                // SAFETY: a getter without arguments.
                #[allow(unsafe_code)]
                let rate = unsafe { range.maxFrameRate() };
                Mode {
                    mode: CameraMode {
                        width: u32::try_from(size.width).unwrap_or(0),
                        height: u32::try_from(size.height).unwrap_or(0),
                        rate_num: (rate * f64::from(RATE_DEN)).round() as u32,
                        rate_den: RATE_DEN,
                        format: pixel_format(kind),
                    },
                    format: format.clone(),
                    range,
                }
            })
        })
        .take(MAX_CAMERA_MODES)
        .collect()
}

/// What a camera's pixels are, by the four letters the system has for it.
const fn pixel_format(kind: u32) -> CameraPixelFormat {
    match &kind.to_be_bytes() {
        b"420v" | b"420f" => CameraPixelFormat::Nv12,
        b"2vuy" | b"yuvs" | b"yuvf" => CameraPixelFormat::Yuy2,
        b"dmb1" | b"jpeg" | b"mjpg" => CameraPixelFormat::Mjpeg,
        b"avc1" | b"hvc1" | b"hev1" => CameraPixelFormat::Compressed,
        _ => CameraPixelFormat::Other,
    }
}

/// Whether a range of rates holds `fps` itself. The system takes no
/// duration outside the range and ends the program over one.
pub(super) fn holds(lowest: f64, highest: f64, fps: u32) -> bool {
    (lowest..=highest).contains(&f64::from(fps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_of_a_camera_are_told_by_their_letters() {
        for (letters, format) in [
            (b"420v", CameraPixelFormat::Nv12),
            (b"420f", CameraPixelFormat::Nv12),
            (b"2vuy", CameraPixelFormat::Yuy2),
            (b"dmb1", CameraPixelFormat::Mjpeg),
            (b"avc1", CameraPixelFormat::Compressed),
            (b"BGRA", CameraPixelFormat::Other),
        ] {
            assert_eq!(pixel_format(u32::from_be_bytes(*letters)), format);
        }
    }

    #[test]
    fn a_rate_is_set_only_where_the_range_holds_it() {
        assert!(holds(1.0, 30.0, 24));
        assert!(holds(1.0, 30.0, 30));
        assert!(!holds(1.0, 30.0, 60));
        // A webcam with the one rate of 30.00003.
        assert!(!holds(30.000_03, 30.000_03, 30));
        assert!(!holds(29.97, 29.97, 30));
    }
}
