//! How the picture of a phone's camera is turned to stand upright. Nothing
//! here calls the system.
//!
//! The sensors of a phone lie on their side in it. Apple's
//! `AVCaptureDevice.h` says of `videoRotationAngleForHorizonLevelCapture`
//! that it is by how much a picture has to be turned "to be horizon-level
//! relative to gravity", that a phone held upright may need 90 degrees for
//! its own cameras, that the angle "may differ between cameras", and that it
//! is 0 for one on a cable, whose place the phone does not know. On its side
//! a phone needs another angle for the front than for the back, because the
//! two look in opposite directions. So the angle is always asked of the
//! camera that runs and never worked out here.
//!
//! It is the angle for *capture*. The other one, for *preview*, turns a
//! picture for a view on the screen: it needs the view, and follows how the
//! interface stands and not how the phone is held.

use core::time::Duration;

/// How long after its pictures were turned a session that does not run may
/// still be busy with that. Apple calls it "a lengthy configuration" and says
/// neither how long it takes nor whether the session counts as running
/// meanwhile.
const TURNED_WITHIN: Duration = Duration::from_secs(3);

/// Whether a session that does not run may stand still because its pictures
/// were turned `ago`. `None`: they never were.
///
/// Only a session that says nothing is excused by it. An interruption or an
/// error the system names ends the camera whenever it comes.
pub(super) fn is_turning(ago: Option<Duration>) -> bool {
    ago.is_some_and(|ago| ago < TURNED_WITHIN)
}

/// The angle to turn the pictures by when they are turned by `now` and the
/// camera asks for `wanted`, in degrees. `None`: they stand right already.
///
/// A connection takes only 0, 90, 180 and 270 (`AVCaptureSession.h`), and
/// setting one makes the system build its way of the pictures anew, so it is
/// set only when it changes.
pub(super) fn turn(now: f64, wanted: f64) -> Option<f64> {
    let wanted = quarter(wanted)?;
    (quarter(now) != Some(wanted)).then_some(wanted)
}

/// `angle` as the quarter of a turn next to it, from 0 to 270.
fn quarter(angle: f64) -> Option<f64> {
    angle
        .is_finite()
        .then(|| (angle / 90.0).round().rem_euclid(4.0) * 90.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_that_is_turned_turns_the_picture() {
        for (now, wanted) in [(0.0, 90.0), (90.0, 0.0), (90.0, 180.0), (0.0, 270.0)] {
            assert_eq!(turn(now, wanted), Some(wanted), "{now} to {wanted}");
        }
    }

    #[test]
    fn a_session_may_stand_still_for_a_while_after_a_turn_and_no_longer() {
        assert!(is_turning(Some(Duration::ZERO)));
        // Well over the half second a session is given to say why it stopped.
        assert!(is_turning(Some(Duration::from_millis(2_900))));
        assert!(!is_turning(Some(TURNED_WITHIN)));
        assert!(!is_turning(Some(Duration::MAX)));
        assert!(!is_turning(None), "nothing was turned");
    }

    #[test]
    fn a_picture_that_stands_right_is_left_alone() {
        for angle in [0.0, 90.0, 180.0, 270.0] {
            assert_eq!(turn(angle, angle), None);
        }
        // The same angle, said another way.
        assert_eq!(turn(0.0, 360.0), None);
        assert_eq!(turn(270.0, -90.0), None);
    }

    #[test]
    fn a_connection_is_given_only_the_angles_it_takes() {
        assert_eq!(turn(0.0, 89.6), Some(90.0));
        assert_eq!(turn(0.0, -90.0), Some(270.0));
        assert_eq!(turn(90.0, 359.0), Some(0.0));
        assert_eq!(turn(90.0, 450.0), None);
        for nonsense in [f64::NAN, f64::INFINITY] {
            assert_eq!(turn(90.0, nonsense), None);
        }
        // Nothing sensible is known of the connection: it is set.
        assert_eq!(turn(f64::NAN, 90.0), Some(90.0));
    }
}
