//! Why the camera of a phone cannot be used, or stopped: the numbers of the
//! system as the reasons of a source. Nothing here calls the system, so the
//! numbers are written out; the names are those of Apple's headers.

use crate::source::{SourceError, SourceKind};

/// `AVAuthorizationStatusRestricted`: whoever manages the phone, or its
/// limits for a child, allows no camera.
const RESTRICTED: isize = 1;

/// `AVAuthorizationStatusDenied`: the user said no before. The system
/// remembers it and does not ask again.
const DENIED: isize = 2;

/// Why the camera may not be used, by the `AVAuthorizationStatus` the system
/// has for it without asking the user.
pub(super) const fn of_permission(status: isize) -> SourceError {
    match status {
        RESTRICTED => SourceError::Disabled(SourceKind::Camera),
        DENIED => SourceError::NotAskedAgain(SourceKind::Camera),
        _ => SourceError::NotAllowed(SourceKind::Camera),
    }
}

/// Why the camera is over, by the `AVCaptureSessionInterruptionReason` of an
/// interruption (`AVCaptureSession.h`).
///
/// `None`: it is not over by that alone. Another application that takes the
/// microphone (2) takes nothing from a session without one, and a number of
/// a later system says nothing here. The session itself says whether it
/// still runs.
pub(super) const fn of_interruption(reason: isize) -> Option<SourceError> {
    Some(match reason {
        // VideoDeviceNotAvailableInBackground
        1 => SourceError::Closed(SourceKind::Camera),
        // VideoDeviceInUseByAnotherClient
        3 => SourceError::InUse(SourceKind::Camera),
        // VideoDeviceNotAvailableWithMultipleForegroundApps
        4 => SourceError::Unavailable("no camera next to another application"),
        // VideoDeviceNotAvailableDueToSystemPressure
        5 => SourceError::Unavailable("the device is too hot or too busy for the camera"),
        // SensitiveContentMitigationActivated
        6 => SourceError::Unavailable("the system stopped the camera over what it saw"),
        _ => return None,
    })
}

/// The domain of the errors of `AVError.h`.
const AV_FOUNDATION: &str = "AVFoundationErrorDomain";

/// What an error of the system means, where it means more than its number.
pub(super) fn of_error(domain: &str, code: isize) -> Option<SourceError> {
    if domain != AV_FOUNDATION {
        return None;
    }
    Some(match code {
        // DeviceAlreadyUsedByAnotherSession, DeviceInUseByAnotherApplication,
        // DeviceLockedForConfigurationByAnotherProcess
        -11_804 | -11_815 | -11_817 => SourceError::InUse(SourceKind::Camera),
        // DeviceWasDisconnected, DeviceNotConnected
        -11_808 | -11_814 => SourceError::Closed(SourceKind::Camera),
        // MediaServicesWereReset: what plays and films for all applications
        // began anew.
        -11_819 => SourceError::DeviceLost,
        // ApplicationIsNotAuthorizedToUseDevice
        -11_852 => SourceError::NotAskedAgain(SourceKind::Camera),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: SourceKind = SourceKind::Camera;

    #[test]
    fn a_user_who_said_no_is_told_apart_from_a_phone_that_allows_none() {
        assert_eq!(of_permission(1), SourceError::Disabled(CAMERA));
        assert_eq!(of_permission(2), SourceError::NotAskedAgain(CAMERA));
        // An answer of a later system is a refusal too.
        assert_eq!(of_permission(7), SourceError::NotAllowed(CAMERA));
    }

    #[test]
    fn an_interruption_that_takes_the_camera_says_who_has_it() {
        assert_eq!(of_interruption(1), Some(SourceError::Closed(CAMERA)));
        assert_eq!(of_interruption(3), Some(SourceError::InUse(CAMERA)));
        for reason in 4..=6 {
            let why = of_interruption(reason);
            assert!(
                matches!(why, Some(SourceError::Unavailable(_))),
                "{reason}: {why:?}"
            );
        }
    }

    #[test]
    fn an_interruption_that_leaves_the_camera_alone_does_not_end_it() {
        for reason in [0, 2, 7, -1] {
            assert_eq!(of_interruption(reason), None, "{reason}");
        }
    }

    #[test]
    fn an_error_says_what_it_means_only_where_it_means_that() {
        let camera = |code| of_error("AVFoundationErrorDomain", code);
        for code in [-11_804, -11_815, -11_817] {
            assert_eq!(camera(code), Some(SourceError::InUse(CAMERA)), "{code}");
        }
        for code in [-11_808, -11_814] {
            assert_eq!(camera(code), Some(SourceError::Closed(CAMERA)), "{code}");
        }
        assert_eq!(camera(-11_819), Some(SourceError::DeviceLost));
        assert_eq!(camera(-11_852), Some(SourceError::NotAskedAgain(CAMERA)));
        assert_eq!(camera(-11_800), None);
        // The same number of somebody else.
        assert_eq!(of_error("NSOSStatusErrorDomain", -11_815), None);
    }
}
