//! The user's own camera on a phone: the picture they see before it is sent, and
//! which of the cameras they see themselves with.

/// Which side of a phone a camera is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraSide {
    /// The side of the display.
    Front,
    Back,
}

/// Where the user's own picture in the camera menu stands. Nobody else sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OwnPicture {
    /// There is none: the menu is closed, or the menu of this platform shows
    /// none.
    #[default]
    Off,
    /// The camera is being opened, or the system asks the user whether it may be
    /// used.
    Starting,
    /// It is on show: "Start camera" works from here on.
    Running,
    /// The user does not let the program use the camera, and the system does not
    /// ask again, or whoever looks after the phone allows none: only its settings
    /// help.
    Refused,
    /// The camera could not be opened: another program has it, there is none, or
    /// whatever else.
    Failed,
}

/// The user's own camera on a phone. Where a computer runs the window it is the
/// default, and nothing of it counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnCamera {
    /// The user's own picture before it is sent: the surface of the camera
    /// preview, while the camera menu is open.
    pub picture: OwnPicture,
    /// The side of the camera whose picture the user sees: that of the menu, else
    /// that of the camera that is on. `None`: there is no picture, or the camera
    /// is on no side.
    pub side: Option<CameraSide>,
    /// The camera of the other side, for `SelectCamera` while the menu is open.
    /// `None`: there is no other to turn to, neither in the menu nor while the
    /// camera is on.
    pub other: Option<u32>,
    /// It is being turned, in the menu or while it is on: the last picture of the
    /// one before stays until there is one of the other.
    pub turning: bool,
    /// "Start camera" was pressed, and the camera runs on for the stream that takes
    /// it over: the picture of the menu is gone, and the stream is not there yet.
    /// It ends with the preview, a moment before the stream is there.
    pub handed_on: bool,
}

impl OwnCamera {
    /// Whether the user sees themselves as in a mirror. What is sent never is.
    pub fn is_mirrored(self) -> bool {
        self.side == Some(CameraSide::Front)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_picture_of_the_front_is_a_mirror() {
        let seen = |side| OwnCamera {
            side,
            ..OwnCamera::default()
        };
        assert!(seen(Some(CameraSide::Front)).is_mirrored());
        assert!(!seen(Some(CameraSide::Back)).is_mirrored());
        assert!(!seen(None).is_mirrored());
    }
}
