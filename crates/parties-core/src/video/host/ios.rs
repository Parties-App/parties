//! The video of an iPhone: its cameras. No test runs it: everything here
//! opens a camera, and only where its user allowed that.

use super::{
    Camera, OpenedSource, ShareSource, ShareTargets, SourceError, VideoHost, VideoSources, apple,
};

/// The cameras of iOS through AVFoundation. It lists no screen and no
/// window, and opens none: this application captures no screen on iOS yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSources;

impl VideoSources for SystemSources {
    fn targets(&self) -> ShareTargets {
        ShareTargets {
            cameras: apple::camera_targets(),
            ..ShareTargets::default()
        }
    }

    fn cameras(&self) -> Vec<Camera> {
        apple::cameras()
    }

    fn open(&self, source: &ShareSource) -> Result<OpenedSource, SourceError> {
        match source {
            ShareSource::Camera { id } => Ok(apple::opened_camera(id)),
            _ => Err(SourceError::Unavailable(
                "only a camera is captured on this device",
            )),
        }
    }
}

impl VideoHost {
    /// Whether the phone has a camera to offer. Asks the system for its list:
    /// opens none, and does not ask the user.
    #[must_use]
    pub fn has_camera(&self) -> bool {
        !self.sources.targets().cameras.is_empty()
    }
}
