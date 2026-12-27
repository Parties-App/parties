//! A source that goes over to another device: the first picture of it is a
//! keyframe, whatever the viewers have just asked for. Test patterns, the
//! software encoder and a transport that delivers at once.

mod support;

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use parties_proto::ids::TrackId;
use parties_proto::media::VideoFlags;
use parties_video::keyframe::KeyframeDecision;
use parties_video::source::synthetic::SyntheticSource;
use parties_video::{
    CapturedFrame, FrameDetail, FrameTransport, OutgoingFrame, SendPipeline, SourceError,
    SourceKind, SourceRequest, VideoSource,
};
use support::{h264_send, software_codecs};

/// Two cameras whose pictures have one size.
struct TwoCameras {
    pattern: SyntheticSource,
    /// The other is wanted.
    turn: Arc<AtomicBool>,
    /// The capture time of the first picture of the other, in microseconds.
    turned_at: Arc<AtomicI64>,
    first_of_the_other: bool,
}

impl VideoSource for TwoCameras {
    fn kind(&self) -> SourceKind {
        SourceKind::Camera
    }

    fn start(&mut self, request: &SourceRequest) -> Result<(), SourceError> {
        self.pattern.start(request)
    }

    fn next_frame(&mut self, timeout: Duration) -> Result<Option<CapturedFrame>, SourceError> {
        let frame = self.pattern.next_frame(timeout)?;
        self.first_of_the_other = false;
        if let Some(frame) = &frame
            && self.turn.swap(false, Ordering::AcqRel)
        {
            self.first_of_the_other = true;
            self.turned_at.store(frame.capture_us, Ordering::Release);
        }
        Ok(frame)
    }

    fn last_frame_detail(&self) -> FrameDetail {
        FrameDetail {
            new_scene: self.first_of_the_other,
            ..FrameDetail::default()
        }
    }
}

/// Whether each frame is a keyframe, and its capture time in milliseconds.
#[derive(Clone, Default)]
struct Sent(Arc<Mutex<Vec<(bool, u32)>>>);

impl Sent {
    fn frames(&self) -> Vec<(bool, u32)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn keyframes(&self) -> usize {
        self.frames()
            .iter()
            .filter(|(keyframe, _)| *keyframe)
            .count()
    }
}

impl FrameTransport for Sent {
    fn send_frame(&mut self, frame: OutgoingFrame) {
        let keyframe = frame.header.flags.contains(VideoFlags::KEYFRAME);
        let mut sent = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        sent.push((keyframe, frame.header.capture_ts_ms));
        drop(sent);
        frame.completion.delivered();
    }
}

fn wait_until(what: &str, holds: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !holds() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_first_picture_of_another_camera_is_a_keyframe_past_the_gate_of_the_viewers() {
    let (turn, turned_at) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicI64::new(0)),
    );
    let sent = Sent::default();
    let source = TwoCameras {
        pattern: SyntheticSource::new(320, 180, 30),
        turn: Arc::clone(&turn),
        turned_at: Arc::clone(&turned_at),
        first_of_the_other: false,
    };
    let pipeline = SendPipeline::start(
        h264_send(TrackId(1), 30, 1_000_000),
        Box::new(source),
        software_codecs(),
        Box::new(sent.clone()),
    )
    .expect("starts");
    wait_until("the share begins", || sent.frames().len() > 2);
    assert_eq!(sent.keyframes(), 1);

    // A viewer gets a keyframe, and no second one within the second.
    assert_eq!(pipeline.request_keyframe(), KeyframeDecision::Accepted);
    wait_until("the viewer's keyframe", || sent.keyframes() == 2);
    assert_eq!(pipeline.request_keyframe(), KeyframeDecision::Coalesced);

    turn.store(true, Ordering::Release);
    wait_until("the other camera", || {
        turned_at.load(Ordering::Acquire) != 0
    });
    let from = (turned_at.load(Ordering::Acquire) / 1000) as u32;
    let of_the_other = |sent: &Sent| -> Vec<bool> {
        let frames = sent.frames().into_iter();
        frames
            .filter(|(_, at)| *at >= from)
            .map(|(keyframe, _)| keyframe)
            .collect()
    };
    wait_until("its pictures", || of_the_other(&sent).len() > 5);
    let keyframes = of_the_other(&sent);
    assert!(keyframes[0], "{keyframes:?}");
    assert!(
        keyframes[1..].iter().all(|keyframe| !keyframe),
        "{keyframes:?}"
    );
}
