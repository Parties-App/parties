//! What the cameras of a Mac have to themselves.

use core::time::Duration;
use std::sync::Arc;

use objc2::available;
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVCaptureSession, AVCaptureVideoDataOutput,
};
use objc2_foundation::NSError;
use parties_encdec::backends::video_toolbox::CoreVideoBuffer;

use super::NOT_ALLOWED;
use super::modes::Mode;
use crate::limits::MAX_SHARE_TARGETS;
use crate::source::SourceError;
use crate::source::apple::inbox::Inbox;
use crate::source::targets::CameraSide;

/// How long a session that stands still is waited for to say why: a Mac is
/// not asked, and takes no camera away.
pub(super) const WORD_WITHIN: Duration = Duration::ZERO;

/// Whether the pictures are asked for as ones Metal can read.
pub(super) const ASKS_FOR_METAL: bool = true;

/// The kinds of cameras that are offered: not the view of a desk that some
/// make. By their names, for the constants of the later ones are not in
/// every system this runs on.
pub(super) fn kinds() -> &'static [&'static str] {
    if available!(macos = 14.0) {
        &[
            "AVCaptureDeviceTypeBuiltInWideAngleCamera",
            "AVCaptureDeviceTypeExternal",
            "AVCaptureDeviceTypeContinuityCamera",
        ]
    } else {
        &[
            "AVCaptureDeviceTypeBuiltInWideAngleCamera",
            "AVCaptureDeviceTypeExternalUnknown",
        ]
    }
}

/// All of `devices`. None is on a side: a Mac is not turned around.
pub(super) fn offered(
    devices: Vec<Retained<AVCaptureDevice>>,
) -> Vec<(Retained<AVCaptureDevice>, Option<CameraSide>)> {
    devices
        .into_iter()
        .take(MAX_SHARE_TARGETS)
        .map(|device| (device, None))
        .collect()
}

/// All of `modes`.
pub(super) const fn offered_modes(modes: Vec<Mode>) -> Vec<Mode> {
    modes
}

/// What a refusal the system remembers means: whatever it is, the system
/// settings change it, and the window says where.
pub(super) const fn refused(_status: AVAuthorizationStatus) -> SourceError {
    NOT_ALLOWED
}

/// An error of the system is told by its number.
pub(super) const fn known(_error: &NSError) -> Option<SourceError> {
    None
}

/// Nothing is attached to a session: the cameras of a Mac stand upright, and
/// the session has no sound to leave alone.
pub(super) struct Attached;

impl Attached {
    pub(super) const fn new(
        _session: &AVCaptureSession,
        _pictures: &AVCaptureVideoDataOutput,
        _device: &AVCaptureDevice,
        _inbox: &Arc<Inbox<CoreVideoBuffer>>,
    ) -> Result<Self, SourceError> {
        Ok(Self)
    }

    pub(super) const fn keep_upright(&mut self) {}

    pub(super) const fn is_turning(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(deprecated)]
    fn the_kinds_of_cameras_are_named_as_the_system_names_them() {
        use objc2_av_foundation::{
            AVCaptureDeviceTypeBuiltInWideAngleCamera, AVCaptureDeviceTypeExternalUnknown,
        };

        // SAFETY: constants every system this runs on has.
        #[allow(unsafe_code)]
        let (built_in, external) = unsafe {
            (
                AVCaptureDeviceTypeBuiltInWideAngleCamera,
                AVCaptureDeviceTypeExternalUnknown,
            )
        };
        assert!(kinds().contains(&built_in.to_string().as_str()));
        // Its name before macOS 14 stands for the same cameras after it.
        let external = external.to_string();
        assert!(
            external.starts_with("AVCaptureDeviceTypeExternal"),
            "{external}"
        );
    }
}
