//! The video of an iPhone: its cameras. No test runs it: everything here
//! opens a camera, and only where its user allowed that.

use super::{Camera, OpenedSource, ShareSource, ShareTargets, SourceError, VideoSources, apple};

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
