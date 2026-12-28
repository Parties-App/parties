//! What the encoder of a share is given, with and without previews: the same
//! pictures at the same rate. Runs of a share are timed against each other
//! here, and the machine is theirs alone meanwhile ([`CALM`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_core::video::SyntheticSources;
use parties_encdec::backends::openh264::{OpenH264DecoderFactory, OpenH264EncoderFactory};
use parties_encdec::{
    Backend, CodecSet, CreateError, EncodeError, EncodedFrame, EncoderConfig, EncoderFactory,
    EncoderInfo, GpuFrame, Platform, Registry, VideoEncoder,
};
use parties_video::Codecs;
use parties_video::source::synthetic::{read_index, render};
use support::STEP;

use super::*;

/// What the encoders of a [`WatchedFactory`] were given.
#[derive(Debug, Default)]
struct Given {
    /// When each picture came in, and the number its pattern drew.
    pictures: Mutex<Vec<(Instant, u32)>>,
    /// Pictures that were not the pattern of their number, bit for bit.
    altered: AtomicU64,
}

impl Given {
    /// Waits until the encoder was given `wanted` pictures, for as long as
    /// they come: a slow machine needs longer for all of them. Fails when
    /// no new one came for a [`STEP`].
    async fn reach(&self, wanted: usize) {
        let began = Instant::now();
        loop {
            let (come, latest) = {
                let pictures = self.pictures.lock().expect("not poisoned");
                let latest = pictures.last().map_or(began, |(at, _)| began.max(*at));
                (pictures.len(), latest)
            };
            if come >= wanted {
                return;
            }
            assert!(
                latest.elapsed() < STEP,
                "{come} of {wanted} pictures had come and no new one for {STEP:?}, \
                 since {:?} after the wait began",
                latest.duration_since(began)
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

/// Makes OpenH264 encoders that note every picture they are given.
struct WatchedFactory {
    given: Arc<Given>,
}

impl EncoderFactory for WatchedFactory {
    fn backend(&self) -> Backend {
        Backend::Nvenc
    }

    fn codecs(&self) -> Option<CodecSet> {
        Some(CodecSet::of(Codec::H264))
    }

    fn create(
        &self,
        config: &EncoderConfig,
        codec: Codec,
    ) -> Result<Box<dyn VideoEncoder>, CreateError> {
        Ok(Box::new(WatchedEncoder {
            inner: OpenH264EncoderFactory.create(config, codec)?,
            given: Arc::clone(&self.given),
        }))
    }
}

struct WatchedEncoder {
    inner: Box<dyn VideoEncoder>,
    given: Arc<Given>,
}

impl VideoEncoder for WatchedEncoder {
    fn encode(
        &mut self,
        frame: &GpuFrame,
        force_keyframe: bool,
    ) -> Result<Option<EncodedFrame>, EncodeError> {
        let now = Instant::now();
        let picture = frame.as_i420();
        let index = picture.and_then(read_index);
        let whole = picture.zip(index).is_some_and(|(picture, index)| {
            render(index, picture.width(), picture.height()).is_ok_and(|drawn| drawn == *picture)
        });
        if !whole {
            self.given.altered.fetch_add(1, Ordering::SeqCst);
        }
        self.given
            .pictures
            .lock()
            .expect("not poisoned")
            .push((now, index.unwrap_or(u32::MAX)));
        self.inner.encode(frame, force_keyframe)
    }

    fn set_bitrate(&mut self, bits_per_second: u32) {
        self.inner.set_bitrate(bits_per_second);
    }

    fn needs_reinit(&self) -> bool {
        self.inner.needs_reinit()
    }

    fn info(&self) -> EncoderInfo {
        EncoderInfo {
            backend: Backend::Nvenc,
            ..self.inner.info()
        }
    }
}

/// A host of test patterns whose encoder notes what it is given, with
/// previews every `interval`.
fn watched_host(interval: Duration) -> (VideoHost, Arc<Given>) {
    let given = Arc::new(Given::default());
    let mut primary = Registry::new(Platform::Windows);
    primary
        .register_encoder(Box::new(WatchedFactory {
            given: Arc::clone(&given),
        }))
        .expect("the vendor backend is in the chain");
    primary
        .register_decoder(Box::new(OpenH264DecoderFactory))
        .expect("OpenH264 is in the chain");
    let host = VideoHost::new(
        Codecs::new(Arc::new(primary), Arc::new(Registry::with_software())),
        CodecSet::of(Codec::H264),
        SyntheticSources,
    )
    .with_preview_interval(interval);
    (host, given)
}

/// How many pictures a run of [`shared_for`] waits for, and from which
/// one on they are timed: the first ones come while the share starts.
const RUN_PICTURES: usize = 100;
const RUN_FROM: usize = 10;

/// How many pairs of runs, one without and one with previews, are compared
/// at most.
const MOST_PAIRS: usize = 3;

/// What a run of a share gave its encoder.
#[derive(Debug)]
struct Run {
    /// How long the pictures from [`RUN_FROM`] to [`RUN_PICTURES`] took.
    took: Duration,
    /// Pictures the source made that the encoder was not given, among
    /// those.
    skipped: u32,
    /// Pictures that were not what the source drew.
    altered: u64,
    /// Previews the server took meanwhile.
    previews: u64,
}

/// Shares a pattern with previews every `interval` until its encoder was
/// given [`RUN_PICTURES`] pictures.
async fn shared_for(seed: u8, client: u8, interval: Duration) -> Run {
    let (host, given) = watched_host(interval);
    let (party, mut mila) = Party::start(seed, Client::with_video(client, host)).await;
    mila.join(party.room).await;
    mila.share(ShareKind::Screen, (320, 180)).await;
    given.reach(RUN_PICTURES).await;
    let pictures: Vec<(Instant, u32)> =
        given.pictures.lock().expect("not poisoned")[RUN_FROM..RUN_PICTURES].to_vec();
    let previews = mila.counters().previews_sent;
    let altered = given.altered.load(Ordering::SeqCst);
    party.server.shutdown().await;
    let (first, last) = (pictures[0], pictures[pictures.len() - 1]);
    let made = last.1.wrapping_sub(first.1) + 1;
    Run {
        took: last.0.duration_since(first.0),
        skipped: made.saturating_sub(u32::try_from(pictures.len()).unwrap_or(u32::MAX)),
        altered,
        previews,
    }
}

/// Whether previews cost the share neither time nor pictures, by the least
/// that any run without them and any run with them needed.
///
/// What else runs on the machine adds time and skipped pictures to a run, but
/// for a picture or two at its start, so the least is what is nearest to the
/// share itself. A capture that waits for its previews does so in every run
/// with previews: its least is as slow as the others. A wait has to add up to
/// more than the bound to be seen, which took about 80 ms for each preview on
/// a PC with four processors. A fault that shows only in some runs has more
/// than one chance to hide.
fn previews_cost_nothing(without: &[Run], with: &[Run]) -> bool {
    let took = |runs: &[Run]| runs.iter().map(|run| run.took).min();
    let skipped = |runs: &[Run]| runs.iter().map(|run| run.skipped).min();
    // Ninety pictures at thirty a second take three seconds, with or
    // without previews: the capture waits for none of them.
    let as_fast =
        took(with) <= took(without).map(|least| least.mul_f64(1.15) + Duration::from_millis(150));
    let as_many = skipped(with) <= skipped(without).map(|least| least + 3);
    as_fast && as_many
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn previews_change_neither_the_frame_rate_nor_what_the_encoder_is_given() {
    let _alone = CALM.write().await;
    let (mut without, mut with) = (Vec::new(), Vec::new());
    for _ in 0..MOST_PAIRS {
        // One preview, at the start, and none after it. Every picture
        // reached the encoder as the source drew it.
        let run = shared_for(233, 108, Duration::from_secs(3600)).await;
        assert_eq!(run.previews, 1, "the one of the start");
        assert_eq!(run.altered, 0);
        without.push(run);
        // As many as a share can make: one after the other.
        let run = shared_for(234, 109, Duration::from_millis(1)).await;
        assert!(run.previews >= 5, "{} previews", run.previews);
        assert_eq!(run.altered, 0);
        with.push(run);
        if previews_cost_nothing(&without, &with) {
            return;
        }
    }
    panic!("previews slow the share down: without them {without:?}, with them {with:?}");
}
