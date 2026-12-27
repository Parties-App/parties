//! Which cameras of a phone are offered, and which of their modes. Nothing
//! here calls the system.

use crate::source::camera_format::wide_modes;
use crate::source::targets::CameraSide;

/// The places in the list of the system of the cameras that are offered, by
/// the side each says it is on: the first at the front, the first at the
/// back, and the first that is on no side, which is one on a cable. In this
/// order: the user is seen first.
///
/// The system is asked for the wide camera of each side only. The other
/// lenses of the back are no cameras of their own to a user who wants to be
/// seen or to show something.
pub(super) fn places(sides: &[Option<CameraSide>]) -> Vec<usize> {
    [Some(CameraSide::Front), Some(CameraSide::Back), None]
        .into_iter()
        .filter_map(|wanted| sides.iter().position(|side| *side == wanted))
        .collect()
}

/// The modes of `listed` a camera is opened in, by the `size` of each and by
/// whether it is `binned`: those of 16:9 ([`wide_modes`]), in an order in which
/// the first of equal ones is the one to take. That is what
/// [`choose_camera_mode`](crate::source::camera_format::choose_camera_mode)
/// takes.
///
/// A binned mode joins the pixels of the sensor, at the cost of sharpness, and
/// comes after all that do not. Else they stay as the system lists them.
pub(super) fn modes<T>(
    listed: Vec<T>,
    size: impl Fn(&T) -> (u32, u32),
    binned: impl Fn(&T) -> bool,
) -> Vec<T> {
    let mut modes = wide_modes(listed, size);
    modes.sort_by_key(binned);
    modes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::camera_format::{CameraMode, CameraPixelFormat, choose_camera_mode};

    const FRONT: Option<CameraSide> = Some(CameraSide::Front);
    const BACK: Option<CameraSide> = Some(CameraSide::Back);

    #[test]
    fn a_phone_offers_one_camera_of_each_side_the_front_first() {
        assert_eq!(places(&[BACK, FRONT]), [1, 0]);
        // Further lenses of a side: the first the system names.
        assert_eq!(places(&[BACK, BACK, FRONT, FRONT]), [2, 0]);
    }

    #[test]
    fn a_camera_on_a_cable_comes_after_those_of_the_device() {
        assert_eq!(places(&[None, BACK, FRONT, None]), [2, 1, 0]);
        assert_eq!(places(&[None]), [0]);
    }

    #[test]
    fn a_side_without_a_camera_is_left_out() {
        assert_eq!(places(&[BACK]), [0]);
        assert_eq!(places(&[]), [0_usize; 0]);
    }

    const fn mode(width: u32, height: u32, fps: u32) -> CameraMode {
        CameraMode {
            width,
            height,
            rate_num: fps,
            rate_den: 1,
            format: CameraPixelFormat::Nv12,
        }
    }

    #[test]
    fn of_equal_modes_the_one_that_is_not_binned_is_taken() {
        let hd = mode(1280, 720, 30);
        let listed = vec![
            (mode(1024, 768, 30), false),
            (hd, true),
            (hd, false),
            (mode(1920, 1080, 30), true),
        ];
        let opened = |modes: &[(CameraMode, bool)], lines| {
            let offered: Vec<_> = modes.iter().map(|&(mode, _)| mode).collect();
            modes[choose_camera_mode(&offered, 65_534, lines, 30).expect("a mode")]
        };
        assert_eq!(opened(&listed[1..], 720), (hd, true), "the first of them");

        let ordered = modes(listed, |(mode, _)| (mode.width, mode.height), |mode| mode.1);
        assert_eq!(opened(&ordered, 720), (hd, false));
        // A binned one is still taken where there is no other.
        assert_eq!(opened(&ordered, 1080), (mode(1920, 1080, 30), true));
        assert_eq!(ordered.len(), 3, "and none of 4:3");
    }
}
