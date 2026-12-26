//! Which cameras of a phone are offered, and which of their modes. Nothing
//! here calls the system.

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
/// whether it is `binned`, in an order in which the first of equal ones is the
/// one to take. That is what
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
    let mut modes = wide(listed, size);
    modes.sort_by_key(binned);
    modes
}

/// Those of `listed` that are of 16:9 if there is one, else all. In the order
/// they are listed.
///
/// A camera of a phone has modes of 4:3 too, and the smallest is chosen that
/// covers the height of a share, which bounds no width: 1024 x 768 before
/// 1280 x 720. The user would be seen in a picture of another shape than from
/// any other camera, scaled from another size.
fn wide<T>(listed: Vec<T>, size: impl Fn(&T) -> (u32, u32)) -> Vec<T> {
    let of_shape = |mode: &T| is_wide(size(mode));
    if listed.iter().any(of_shape) {
        listed.into_iter().filter(of_shape).collect()
    } else {
        listed
    }
}

/// Whether a size is of 16:9, to a fiftieth: cameras call 1366 x 768 and
/// 848 x 480 that too. 16:10 and the 17:9 of cinemas are not near it.
fn is_wide((width, height): (u32, u32)) -> bool {
    let (across, down) = (u64::from(width) * 9, u64::from(height) * 16);
    across > 0 && across.abs_diff(down) * 50 <= down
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

    fn used(listed: &[CameraMode]) -> Vec<CameraMode> {
        modes(listed.to_vec(), |mode| (mode.width, mode.height), |_| false)
    }

    #[test]
    fn a_phone_is_opened_in_16_to_9_and_not_in_a_smaller_4_to_3() {
        let listed = [
            mode(640, 480, 30),
            mode(960, 540, 30),
            mode(1024, 768, 30),
            mode(1280, 720, 30),
            mode(1280, 720, 60),
            mode(1920, 1080, 30),
            mode(1920, 1440, 30),
        ];
        // As the engine asks: the height of the share, and no width.
        let opened = |modes: &[CameraMode], lines| {
            let chosen = choose_camera_mode(modes, 65_534, lines, 30).expect("a mode");
            (modes[chosen].width, modes[chosen].height)
        };
        assert_eq!(opened(&listed, 720), (1024, 768), "the reason for the rule");

        let modes = used(&listed);
        assert_eq!(opened(&modes, 720), (1280, 720));
        assert_eq!(opened(&modes, 1080), (1920, 1080));
        assert_eq!(opened(&modes, 480), (960, 540));
        // In the order of the system, for the first of equal ones is taken.
        let kept = [listed[1], listed[3], listed[4], listed[5]];
        assert_eq!(modes, kept);
    }

    #[test]
    fn of_equal_modes_the_one_that_is_not_binned_is_taken() {
        let hd = mode(1280, 720, 30);
        let listed = vec![(hd, true), (hd, false), (mode(1920, 1080, 30), true)];
        let opened = |modes: &[(CameraMode, bool)], lines| {
            let offered: Vec<_> = modes.iter().map(|&(mode, _)| mode).collect();
            modes[choose_camera_mode(&offered, 65_534, lines, 30).expect("a mode")]
        };
        assert_eq!(opened(&listed, 720), (hd, true), "the first of equal ones");

        let ordered = modes(listed, |(mode, _)| (mode.width, mode.height), |mode| mode.1);
        assert_eq!(opened(&ordered, 720), (hd, false));
        // A binned one is still taken where there is no other.
        assert_eq!(opened(&ordered, 1080), (mode(1920, 1080, 30), true));
    }

    #[test]
    fn a_camera_without_16_to_9_keeps_all_it_has() {
        let listed = [
            mode(640, 480, 30),
            mode(1280, 800, 30),
            mode(4096, 2160, 30),
        ];
        assert_eq!(used(&listed), listed);
        assert_eq!(used(&[]), []);
    }

    #[test]
    fn the_shape_is_told_from_any_size() {
        for size in [(1366, 768), (848, 480), (1920, 1088), (3840, 2160)] {
            assert!(is_wide(size), "{size:?}");
        }
        for size in [
            (720, 1280),
            (0, 0),
            (0, 720),
            (1280, 0),
            (u32::MAX, u32::MAX),
        ] {
            assert!(!is_wide(size), "{size:?}");
        }
    }
}
