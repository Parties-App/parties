//! Why something could not be captured, or not any more.

use parties_core::video::{SourceError, SourceKind};

use crate::msg;

/// Why something could not be captured. What the system said about it (a
/// status code, the name of a call) is for a log, not for the user.
pub(super) fn source_error_text(error: &SourceError) -> &'static str {
    match error {
        SourceError::Closed(SourceKind::Camera) => msg::error_gone(),
        SourceError::Closed(_) => msg::capture_closed(),
        SourceError::DeviceLost => msg::capture_device_lost(),
        SourceError::Unavailable(_) => msg::capture_unavailable(),
        SourceError::Platform { .. } => msg::capture_refused(),
        SourceError::NotAllowed(SourceKind::Camera)
        | SourceError::NotAskedAgain(SourceKind::Camera) => camera_not_allowed(),
        // Only macOS asks its user about a screen.
        SourceError::NotAllowed(_) => msg::capture_not_allowed_mac(),
        SourceError::InUse(SourceKind::Camera) => msg::camera_in_use(),
        SourceError::Disabled(SourceKind::Camera) => msg::camera_disabled(),
        SourceError::Stopped => msg::capture_stopped(),
        // A reason a later version of the capture names.
        _ => msg::capture_failed(),
    }
}

/// What the window says of a camera preview that ended by itself: the
/// camera did not open, or broke while it ran.
pub fn camera_preview_failed(error: &SourceError) -> &'static str {
    match error {
        SourceError::Closed(_) | SourceError::DeviceLost => msg::camera_preview_gone(),
        SourceError::NotAllowed(_) | SourceError::NotAskedAgain(_) => camera_not_allowed(),
        SourceError::Disabled(_) => msg::camera_disabled(),
        _ => msg::camera_preview_failed(),
    }
}

/// The user does not let the program use the camera, now or at all.
fn camera_not_allowed() -> &'static str {
    if crate::ON_A_MAC {
        msg::camera_not_allowed_mac()
    } else {
        msg::camera_not_allowed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_of_the_user_names_what_they_refused() {
        let screen = SourceError::NotAllowed(SourceKind::Screen);
        assert_eq!(source_error_text(&screen), msg::capture_not_allowed_mac());
        let refused = [
            SourceError::NotAllowed(SourceKind::Camera),
            SourceError::NotAskedAgain(SourceKind::Camera),
        ];
        for error in refused {
            assert_eq!(source_error_text(&error), camera_not_allowed());
            assert_eq!(camera_preview_failed(&error), camera_not_allowed());
        }
        // The settings of a Mac are named on a Mac alone.
        let of_a_mac = camera_not_allowed() == msg::camera_not_allowed_mac();
        assert_eq!(of_a_mac, crate::ON_A_MAC);
    }

    #[test]
    fn a_camera_that_is_there_and_does_not_open_says_why() {
        let held = SourceError::InUse(SourceKind::Camera);
        assert_eq!(source_error_text(&held), msg::camera_in_use());
        assert_eq!(camera_preview_failed(&held), msg::camera_preview_failed());
        let off = SourceError::Disabled(SourceKind::Camera);
        assert_eq!(source_error_text(&off), msg::camera_disabled());
        assert_eq!(camera_preview_failed(&off), msg::camera_disabled());
    }

    #[test]
    fn a_camera_that_was_pulled_out_is_no_window_that_was_closed() {
        let camera = SourceError::Closed(SourceKind::Camera);
        assert_eq!(source_error_text(&camera), "It is not there any more.");
        let window = SourceError::Closed(SourceKind::Window);
        assert_eq!(source_error_text(&window), msg::capture_closed());
    }
}
