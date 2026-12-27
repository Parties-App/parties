//! The end of a camera preview: how its thread is told, and the camera it may
//! leave running for a share.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use parties_video::SourceRequest;
use tokio::sync::watch;

use super::super::{OpenedSource, ShareSource};

/// A camera that runs and has no owner yet: on its way from the preview
/// into a share. It stops when it is dropped.
pub(crate) struct RunningCamera {
    /// `None` once it was taken.
    opened: Option<OpenedSource>,
    source: ShareSource,
    request: SourceRequest,
}

impl RunningCamera {
    pub(super) fn new(opened: OpenedSource, source: ShareSource, request: SourceRequest) -> Self {
        Self {
            opened: Some(opened),
            source,
            request,
        }
    }

    /// Whether it is the camera `source` and runs as `request` asks.
    pub(crate) fn runs_as(&self, source: &ShareSource, request: &SourceRequest) -> bool {
        self.source == *source && self.request == *request
    }

    /// The source, which goes on running with its new owner.
    pub(crate) fn take(mut self) -> Option<OpenedSource> {
        self.opened.take()
    }
}

impl Drop for RunningCamera {
    fn drop(&mut self) {
        if let Some(opened) = &mut self.opened {
            opened.source.stop();
        }
    }
}

/// How the thread of a preview is told to end, and what it leaves.
pub(super) struct End {
    /// [`End::GOES_ON`], or the first of the others that was said.
    told: AtomicU8,
    left: Mutex<Option<RunningCamera>>,
    /// The thread has ended: its camera is released, or left here.
    over: watch::Sender<bool>,
}

impl End {
    pub(super) const GOES_ON: u8 = 0;
    pub(super) const STOP: u8 = 1;
    /// For a share, which takes the camera over.
    pub(super) const HAND_OVER: u8 = 2;
    /// For a share of another camera.
    pub(super) const GIVE_WAY: u8 = 3;

    pub(super) fn new() -> Self {
        Self {
            told: AtomicU8::new(Self::GOES_ON),
            left: Mutex::default(),
            over: watch::Sender::new(false),
        }
    }

    /// Whether a share waits for the camera.
    pub(super) fn is_for_a_share(&self) -> bool {
        matches!(self.told(), Self::HAND_OVER | Self::GIVE_WAY)
    }

    /// Returns once the thread has ended.
    pub(super) async fn over(&self) {
        // The sender is `self`: it outlives the wait.
        let _ = self.over.subscribe().wait_for(|over| *over).await;
    }

    /// The thread has ended.
    pub(super) fn is_over(&self) {
        self.over.send_replace(true);
    }

    /// The first word counts: a camera that is stopped is given to nobody.
    pub(super) fn tell(&self, word: u8) {
        let _ =
            self.told
                .compare_exchange(Self::GOES_ON, word, Ordering::AcqRel, Ordering::Acquire);
    }

    pub(super) fn told(&self) -> u8 {
        self.told.load(Ordering::Acquire)
    }

    pub(super) fn left(&self) -> MutexGuard<'_, Option<RunningCamera>> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
