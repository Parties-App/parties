//! What the hosts of macOS and iOS do alike: the cameras of AVFoundation,
//! and sources whose pictures are in the buffers of the system.

use parties_encdec::{Codec, CodecSet};
use parties_video::source::apple::camera::{self, CameraSource};
use parties_video::source::apple::transfer::{VideoToolboxPreview, VideoToolboxScaler};
use parties_video::source::targets::CameraTarget;
use parties_video::{Codecs, SourceError, VideoSource};

use super::{Camera, OpenedSource, ShareSource, SystemSources, VideoHost};

/// `source`, whose pictures are in CoreVideo buffers, as those of every
/// source of these systems are.
pub(super) fn opened(source: impl VideoSource + 'static) -> OpenedSource {
    OpenedSource {
        source: Box::new(source),
        // The encoder needs no device to read the pictures.
        device: None,
        scaler: Some(VideoToolboxScaler::factory()),
        preview: Some(VideoToolboxPreview::factory()),
    }
}

/// The camera `id`. It is not opened before it is started.
pub(super) fn opened_camera(id: &str) -> OpenedSource {
    opened(CameraSource::new(id))
}

/// `listed`, or nothing: a device whose cameras cannot be listed has none to
/// offer.
fn or_none<T>(listed: Result<Vec<T>, SourceError>) -> Vec<T> {
    listed.unwrap_or_else(|error| {
        tracing::warn!(%error, "the cameras could not be listed");
        Vec::new()
    })
}

/// The cameras as a picker lists them. None is opened, and the user is not
/// asked.
pub(super) fn camera_targets() -> Vec<CameraTarget> {
    or_none(camera::targets())
}

/// The cameras with their modes. None is opened, and the user is not asked.
pub(super) fn cameras() -> Vec<Camera> {
    or_none(camera::cameras())
        .into_iter()
        .map(|device| Camera {
            name: device.name,
            source: ShareSource::Camera { id: device.id },
            modes: device.modes,
        })
        .collect()
}

impl VideoHost {
    /// The video of a Mac or an iPhone: what [`SystemSources`] lists, and the
    /// built-in codecs, hardware first. It tells a room what it decodes as
    /// [`VideoHost::patterns`] does.
    #[must_use]
    pub fn system() -> Self {
        Self::new(Codecs::builtin(), Self::software_decode(), SystemSources)
            .with_hardware_decode(CodecSet::of(Codec::H265))
    }
}
