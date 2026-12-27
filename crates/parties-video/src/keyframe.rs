//! The publisher's keyframe request discipline.
//!
//! Viewers ask for a keyframe through the server when they lose a frame, start
//! watching, or resume after a backlog. The server already coalesces the
//! requests of one track, and every viewer retries with a growing backoff
//! ([`parties_media::VideoReceiveRouter`]), so the publisher forces at most
//! one keyframe per [`VIDEO_KEYFRAME_REQUEST_COOLDOWN_MS`] and drops the
//! requests in between: a request it drops is repeated by its viewer if the
//! keyframe it was waiting for does not arrive.
//!
//! The send controller's own request after a failed send
//! ([`parties_media::VideoSendController::take_keyframe_request`]) and the
//! first frame of a new encoder are not gated: a reference was lost on the
//! sender's side, and every viewer needs the keyframe. Neither is the first
//! picture of another camera ([`NewScene`]): nothing in it is like the picture
//! before.
//!
//! A frame the server refused for a limit of the publisher's roles is
//! neither: the pipeline holds and then forces one keyframe
//! ([`crate::refusal`]), and that keyframe starts the cooldown here
//! ([`KeyframeRequestGate::note_forced`]), so that the viewers who ask
//! because of the same refusal do not get a second one.

use std::sync::atomic::{AtomicI64, Ordering};

use parties_media::VIDEO_KEYFRAME_REQUEST_COOLDOWN_MS;

/// The cooldown between two forced keyframes, in microseconds.
pub const KEYFRAME_COOLDOWN_US: i64 = VIDEO_KEYFRAME_REQUEST_COOLDOWN_MS as i64 * 1000;

/// What [`KeyframeRequestGate::offer`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyframeDecision {
    /// Force a keyframe on the next frame.
    Accepted,
    /// A keyframe was forced less than one cooldown ago: the request is
    /// dropped (the viewer's retry covers it).
    Coalesced,
}

/// The cooldown of viewers' keyframe requests for one published track.
/// Pure: time is an argument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyframeRequestGate {
    /// When the last request was accepted. `None`: never.
    last_us: Option<i64>,
}

impl KeyframeRequestGate {
    /// A gate that accepts the first request.
    #[must_use]
    pub const fn new() -> Self {
        Self { last_us: None }
    }

    /// A viewer's request arrives at `now_us`.
    pub fn offer(&mut self, now_us: i64) -> KeyframeDecision {
        if self
            .last_us
            .is_some_and(|last| now_us.saturating_sub(last) < KEYFRAME_COOLDOWN_US)
        {
            return KeyframeDecision::Coalesced;
        }
        self.last_us = Some(now_us);
        KeyframeDecision::Accepted
    }

    /// The pipeline forced a keyframe of its own at `now_us`, to answer a
    /// refusal of the server ([`crate::refusal`]). It answers the viewers'
    /// requests of the cooldown that starts now as well: they ask because
    /// of the same refused frames.
    pub const fn note_forced(&mut self, now_us: i64) {
        self.last_us = Some(now_us);
    }

    /// Forgets the last request: a new share starts.
    pub const fn reset(&mut self) {
        self.last_us = None;
    }
}

/// From which picture on a source shows something else altogether
/// ([`FrameDetail::new_scene`](crate::FrameDetail::new_scene)): the capture
/// thread says it, and the encode thread makes that picture a keyframe, or the
/// first one after it that it gets.
#[derive(Debug)]
pub(crate) struct NewScene {
    /// The capture time of that picture; [`NewScene::NONE`] without one.
    from_us: AtomicI64,
}

impl NewScene {
    const NONE: i64 = i64::MAX;

    /// The picture captured at `capture_us` is the first.
    pub(crate) fn begins(&self, capture_us: i64) {
        self.from_us.store(capture_us, Ordering::Release);
    }

    /// Whether the picture captured at `capture_us` is the first of it that is
    /// asked about. One from before, which still waited, is not.
    pub(crate) fn has_begun(&self, capture_us: i64) -> bool {
        let from_us = self.from_us.load(Ordering::Acquire);
        capture_us >= from_us
            && from_us != Self::NONE
            && self
                .from_us
                .compare_exchange(from_us, Self::NONE, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}

impl Default for NewScene {
    fn default() -> Self {
        Self {
            from_us: AtomicI64::new(Self::NONE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_keyframe_per_cooldown() {
        let mut gate = KeyframeRequestGate::new();
        assert_eq!(gate.offer(0), KeyframeDecision::Accepted);
        assert_eq!(gate.offer(1), KeyframeDecision::Coalesced);
        assert_eq!(
            gate.offer(KEYFRAME_COOLDOWN_US - 1),
            KeyframeDecision::Coalesced
        );
        assert_eq!(gate.offer(KEYFRAME_COOLDOWN_US), KeyframeDecision::Accepted);
        // A coalesced request does not move the window.
        assert_eq!(
            gate.offer(KEYFRAME_COOLDOWN_US + 500_000),
            KeyframeDecision::Coalesced
        );
        assert_eq!(
            gate.offer(2 * KEYFRAME_COOLDOWN_US),
            KeyframeDecision::Accepted
        );
    }

    #[test]
    fn a_storm_of_requests_forces_one_per_second() {
        let mut gate = KeyframeRequestGate::new();
        // 50 viewers asking every 20 ms for ten seconds.
        let accepted = (0..500)
            .flat_map(|tick| (0..50).map(move |_| tick * 20_000))
            .filter(|&now| gate.offer(now) == KeyframeDecision::Accepted)
            .count();
        assert_eq!(accepted, 10);
    }

    #[test]
    fn a_keyframe_the_pipeline_forced_answers_the_requests_of_its_second() {
        let mut gate = KeyframeRequestGate::new();
        gate.note_forced(5_000_000);
        assert_eq!(gate.offer(5_000_001), KeyframeDecision::Coalesced);
        assert_eq!(
            gate.offer(5_000_000 + KEYFRAME_COOLDOWN_US - 1),
            KeyframeDecision::Coalesced
        );
        assert_eq!(
            gate.offer(5_000_000 + KEYFRAME_COOLDOWN_US),
            KeyframeDecision::Accepted
        );
    }

    #[test]
    fn a_new_scene_begins_with_its_own_first_picture_and_once() {
        let scene = NewScene::default();
        assert!(!scene.has_begun(5));
        scene.begins(100);
        assert!(!scene.has_begun(99), "a picture of the scene before");
        // The first was replaced by a newer one on its way.
        assert!(scene.has_begun(133));
        assert!(!scene.has_begun(166));
        scene.begins(200);
        assert!(scene.has_begun(200));
    }

    #[test]
    fn reset_accepts_at_once() {
        let mut gate = KeyframeRequestGate::new();
        assert_eq!(gate.offer(100), KeyframeDecision::Accepted);
        gate.reset();
        assert_eq!(gate.offer(101), KeyframeDecision::Accepted);
    }
}
