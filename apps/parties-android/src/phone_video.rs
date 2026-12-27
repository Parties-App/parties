//! The video of the phone: a watched stream is decoded and the camera is
//! encoded by the codecs of the phone, and what they cannot do is done on the
//! processor.

use std::sync::{Arc, OnceLock};

use parties_core::VideoSources;
use parties_core::video::{DrawingCard, VideoHost};
use parties_encdec::{
    Backend, Codec, CodecSet, CreateError, DecoderConfig, DecoderFactory, EncoderConfig,
    EncoderFactory, Registry, RegistryError, VideoDecoder, VideoEncoder,
};
use parties_video::Codecs;

/// The video of a client that shares `sources`, and whose `registry` has the
/// decoders and the encoders these find in addition. A room is told of H.265,
/// which nothing decodes on the processor, once a decoder of it could be made.
/// The decoders of the phone leave their pictures where the window draws them
/// as long as `drawing_card` has one.
///
/// # Errors
///
/// `registry` is not that of Android, or has codecs of the phone already.
pub fn host<D: DecoderFactory + 'static, E: EncoderFactory + 'static>(
    mut registry: Registry,
    decoders: impl Fn() -> D + Send + Sync + 'static,
    encoders: impl Fn() -> E + Send + Sync + 'static,
    sources: impl VideoSources,
    drawing_card: impl Fn() -> Option<DrawingCard> + Send + Sync + 'static,
) -> Result<VideoHost, RegistryError> {
    registry.register_decoder(Box::new(AskedOnce::new(decoders)))?;
    registry.register_encoder(Box::new(AskedOnce::new(encoders)))?;
    let codecs = Codecs::new(Arc::new(registry), Arc::new(Registry::with_software()));
    let on_the_processor = VideoHost::synthetic().decode_codecs();
    Ok(VideoHost::new(codecs, on_the_processor, sources)
        .with_hardware_decode(CodecSet::of(Codec::H265))
        .with_drawing_card(drawing_card))
}

/// The codecs of one kind of the phone, which it is asked for once, on the thread that
/// first wants to know. That is one of the engine's, soon after the start,
/// when it looks at what the client can encode; the window does not wait for
/// the answer.
struct AskedOnce<A, F> {
    ask: A,
    found: OnceLock<F>,
}

impl<A: Fn() -> F, F> AskedOnce<A, F> {
    const fn new(ask: A) -> Self {
        Self {
            ask,
            found: OnceLock::new(),
        }
    }

    fn found(&self) -> &F {
        self.found.get_or_init(&self.ask)
    }
}

impl<A: Fn() -> F + Send + Sync, F: DecoderFactory> DecoderFactory for AskedOnce<A, F> {
    fn backend(&self) -> Backend {
        Backend::MediaCodec
    }

    fn codecs(&self) -> Option<CodecSet> {
        self.found().codecs()
    }

    fn create(&self, config: &DecoderConfig) -> Result<Box<dyn VideoDecoder>, CreateError> {
        self.found().create(config)
    }
}

impl<A: Fn() -> F + Send + Sync, F: EncoderFactory> EncoderFactory for AskedOnce<A, F> {
    fn backend(&self) -> Backend {
        Backend::MediaCodec
    }

    fn codecs(&self) -> Option<CodecSet> {
        self.found().codecs()
    }

    fn create(
        &self,
        config: &EncoderConfig,
        codec: Codec,
    ) -> Result<Box<dyn VideoEncoder>, CreateError> {
        self.found().create(config, codec)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use parties_core::video::SyntheticSources;
    use parties_encdec::{EncoderConfig, Machine, Platform};

    use super::*;

    /// A phone that lists H.264 and makes nothing.
    struct Busy;

    impl DecoderFactory for Busy {
        fn backend(&self) -> Backend {
            Backend::MediaCodec
        }

        fn codecs(&self) -> Option<CodecSet> {
            Some(CodecSet::of(Codec::H264))
        }

        fn create(&self, _config: &DecoderConfig) -> Result<Box<dyn VideoDecoder>, CreateError> {
            Err(CreateError::Unavailable {
                backend: Backend::MediaCodec,
                reason: "every instance is in use",
            })
        }
    }

    impl EncoderFactory for Busy {
        fn backend(&self) -> Backend {
            Backend::MediaCodec
        }

        fn codecs(&self) -> Option<CodecSet> {
            Some(CodecSet::of(Codec::H264))
        }

        fn create(
            &self,
            _config: &EncoderConfig,
            _codec: Codec,
        ) -> Result<Box<dyn VideoEncoder>, CreateError> {
            Err(CreateError::Unavailable {
                backend: Backend::MediaCodec,
                reason: "every instance is in use",
            })
        }
    }

    /// Finds [`Busy`], and counts how often it is asked.
    fn counting(asked: &Arc<AtomicUsize>) -> impl Fn() -> Busy + Send + Sync + use<> {
        let asked = Arc::clone(asked);
        move || {
            asked.fetch_add(1, Ordering::Relaxed);
            Busy
        }
    }

    #[test]
    fn the_phone_is_asked_once_and_only_when_a_codec_is_wanted() {
        let (decoders, encoders) = (Arc::default(), Arc::default());
        let mut registry = Registry::new(Platform::Android);
        registry
            .register_decoder(Box::new(AskedOnce::new(counting(&decoders))))
            .expect("the backend of the platform");
        registry
            .register_encoder(Box::new(AskedOnce::new(counting(&encoders))))
            .expect("the backend of the platform");
        let asked = || {
            (
                decoders.load(Ordering::Relaxed),
                encoders.load(Ordering::Relaxed),
            )
        };
        assert_eq!(asked(), (0, 0), "nobody watches or films");

        let h264 = CodecSet::of(Codec::H264);
        let listed = Machine::new(Platform::Android)
            .with_decoder(Backend::MediaCodec, h264)
            .with_encoder(Backend::MediaCodec, h264);
        assert_eq!(registry.machine(), listed);
        let config = DecoderConfig::new(Codec::H264);
        assert!(registry.create_decoder(&config).is_err());
        assert_eq!(asked(), (1, 1));
    }

    /// The host of a phone whose codecs are all in use.
    fn busy_host(platform: Platform) -> Result<VideoHost, RegistryError> {
        host(
            Registry::new(platform),
            || Busy,
            || Busy,
            SyntheticSources,
            || None,
        )
    }

    /// Until a decoder of H.265 was made, no publisher picks it for us.
    #[test]
    fn a_room_is_told_what_the_processor_decodes_and_no_h265_yet() {
        let host = busy_host(Platform::Android).expect("a host");
        let codecs = host.decode_codecs();
        assert_eq!(codecs, CodecSet::of(Codec::H264).with(Codec::Av1));
        let looked_for = format!("hardware_decode: {:?}", CodecSet::of(Codec::H265));
        assert!(format!("{host:?}").contains(&looked_for), "{host:?}");
    }

    #[test]
    fn another_system_has_no_codecs_of_a_phone() {
        assert!(busy_host(Platform::Other).is_err());
    }
}
