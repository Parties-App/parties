//! How a send pipeline starts, and what of it changes while it runs.

use parties_encdec::{Codec, CodecSet, NativeHandle};
use parties_media::{
    VIDEO_ADAPT_MIN_BITRATE, VIDEO_DEFAULT_BITRATE, VIDEO_MAX_BITRATE, VIDEO_MIN_BITRATE,
    VideoSendControllerConfig,
};
use parties_proto::ids::TrackId;

use crate::limits::{MAX_FPS, MIN_FPS};
use crate::scale::ScalerFactory;
use crate::sizing::{Scale, encode_size};
use crate::source::SourceRequest;

/// How a send pipeline starts.
#[derive(Clone, Debug)]
pub struct SendConfig {
    /// The published track.
    pub track: TrackId,
    /// Frames per second, clamped to [`MIN_FPS`]..=[`MAX_FPS`].
    pub fps: u32,
    /// The user's ceiling, in bits per second, clamped to
    /// [`VIDEO_MIN_BITRATE`]..=[`VIDEO_MAX_BITRATE`].
    pub target_bitrate_bps: u32,
    /// The floor of the adaptation, in bits per second
    /// ([`VIDEO_ADAPT_MIN_BITRATE`] for a screen,
    /// [`CAMERA_MIN_BITRATE_BPS`] for a camera); lowered to the target when
    /// above it.
    pub min_bitrate_bps: u32,
    /// The codec to try first.
    pub preferred_codec: Codec,
    /// The codecs every viewer in the room can decode
    /// (`08-client-design.md` section 5.3).
    pub allowed_codecs: CodecSet,
    /// The scale setting.
    pub scale: Scale,
    /// The largest encode size, if any (a camera preset).
    pub max_size: Option<(u32, u32)>,
    /// The largest height of a picture that is higher than wide, for a
    /// source whose pictures turn (the camera of a phone). The height of
    /// [`Self::max_size`] then bounds its width, so that a picture keeps
    /// its size when the phone is turned. `None`: `max_size` holds as it is
    /// for those too.
    pub upright_height: Option<u32>,
    /// The Direct3D 11 device the source's textures live on, for the
    /// encoders that take textures (Windows).
    pub device: Option<NativeHandle>,
    /// The scaler of the source's frames on the GPU, on that device
    /// ([`crate::scale`]). `None`: such frames are encoded at their
    /// captured size.
    pub scaler: Option<ScalerFactory>,
    /// Overrides of the send controller's settings; the target and the
    /// floor above win over the ones in it.
    pub controller: VideoSendControllerConfig,
}

impl SendConfig {
    /// A screen share of `track` with the default settings: 30 frames per
    /// second, 2 Mbps, AV1 preferred, every codec allowed, full scale.
    #[must_use]
    pub fn new(track: TrackId) -> Self {
        Self {
            track,
            fps: 30,
            target_bitrate_bps: VIDEO_DEFAULT_BITRATE,
            min_bitrate_bps: VIDEO_ADAPT_MIN_BITRATE,
            preferred_codec: Codec::Av1,
            allowed_codecs: CodecSet::ALL,
            scale: Scale::Full,
            max_size: None,
            upright_height: None,
            device: None,
            scaler: None,
            controller: VideoSendControllerConfig::default(),
        }
    }

    /// What the source is asked for when the pipeline starts.
    #[must_use]
    pub fn source_request(&self) -> SourceRequest {
        SourceRequest {
            fps: self.fps.clamp(MIN_FPS, MAX_FPS),
            max_size: self.max_size,
        }
    }

    /// The controller's settings for this configuration.
    #[must_use]
    pub fn controller_config(&self) -> VideoSendControllerConfig {
        let target = self
            .target_bitrate_bps
            .clamp(VIDEO_MIN_BITRATE, VIDEO_MAX_BITRATE);
        VideoSendControllerConfig {
            target_bitrate_bps: target,
            min_bitrate_bps: self.min_bitrate_bps.min(target),
            ..self.controller
        }
    }
}

/// What a running pipeline reads for each new encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) scale: Scale,
    pub(super) max_size: Option<(u32, u32)>,
    pub(super) upright_height: Option<u32>,
    pub(super) preferred_codec: Codec,
    pub(super) allowed_codecs: CodecSet,
}

impl Settings {
    pub(super) const fn of(config: &SendConfig) -> Self {
        Self {
            scale: config.scale,
            max_size: config.max_size,
            upright_height: config.upright_height,
            preferred_codec: config.preferred_codec,
            allowed_codecs: config.allowed_codecs,
        }
    }

    /// The size a captured picture is encoded at.
    pub(super) fn encode_size(&self, width: u32, height: u32) -> (u32, u32) {
        let largest = match (self.max_size, self.upright_height) {
            (Some((_, side)), Some(upright)) if height > width => Some((side, upright)),
            (largest, _) => largest,
        };
        encode_size(width, height, self.scale, largest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upright_picture_keeps_its_size_when_its_height_has_a_bound_of_its_own() {
        let mut config = SendConfig {
            max_size: Some((65_534, 720)),
            ..SendConfig::new(TrackId(1))
        };
        let size = |config: &SendConfig, w, h| Settings::of(config).encode_size(w, h);
        assert_eq!(size(&config, 720, 1280), (404, 720));

        config.upright_height = Some(2160);
        assert_eq!(size(&config, 1280, 720), (1280, 720));
        assert_eq!(size(&config, 720, 1280), (720, 1280));
        // The short side is held as the height of a wide one is.
        assert_eq!(size(&config, 1080, 1920), (720, 1280));
        // And the height by its bound, which is that of the roles.
        config.upright_height = Some(1080);
        assert_eq!(size(&config, 720, 1280), (606, 1080));
        // A square is not upright.
        assert_eq!(size(&config, 1000, 1000), (720, 720));
    }
}
