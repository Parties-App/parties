//! Whether the volume of the stream on the stage is open, and for which
//! stream. The [`Navigation`](super::navigation::Navigation) has it: "back"
//! folds it up before anything else goes, and so does everything that takes
//! the stream from under it.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use lurq::core::Signal;

use super::{
    connection_lost::lost_in_front,
    own_room::{OwnRoom, is_filled},
    places::Place,
    stage_sound::StageSound,
    whole::Whole,
};
use crate::{model::StreamName, view_model::ShellModel};

/// One time the volume was opened. What a finger does is about that time
/// alone: the next one may be about the same stream and is another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Opening {
    pub(super) stream: StreamName,
    /// Over the picture that fills the phone, and not on the stage.
    pub(super) is_filled: bool,
    pub(super) number: u32,
}

/// Clones are the same volume.
#[derive(Clone)]
pub(super) struct OpenVolume {
    now: Signal<Option<Opening>>,
    /// Counts the times it was opened.
    times: Arc<AtomicU32>,
    /// "Back" folded it up last.
    by_back: Arc<AtomicBool>,
}

impl OpenVolume {
    pub(super) fn new() -> Self {
        Self {
            now: Signal::new(None),
            times: Arc::default(),
            by_back: Arc::default(),
        }
    }

    pub(super) fn open(&self, stream: StreamName, is_filled: bool) {
        self.by_back.store(false, Ordering::Relaxed);
        self.now.set(Some(Opening {
            stream,
            is_filled,
            number: self.times.fetch_add(1, Ordering::Relaxed),
        }));
    }

    /// What is open. A render that asks follows it.
    pub(super) fn now(&self) -> Option<Opening> {
        self.now.get()
    }

    /// What is open of `stream` on the stage, or over it where it fills the
    /// phone. A render that asks follows it.
    pub(super) fn of(&self, stream: StreamName, is_filled: bool) -> Option<Opening> {
        self.now()
            .filter(|open| (open.stream, open.is_filled) == (stream, is_filled))
    }

    /// Whether it is open for `sound`, on the stage or over the picture that
    /// fills the phone. A render that asks follows it.
    pub(super) fn is_open_for(&self, sound: Option<&StageSound>, is_filled: bool) -> bool {
        sound.is_some_and(|sound| self.of(sound.stream, is_filled).is_some())
    }

    /// Whether `opening` is what is open, for a handler to ask.
    pub(super) fn is(&self, opening: Opening) -> bool {
        self.now.get_untracked() == Some(opening)
    }

    /// Folds it up when it is not seen any more where it was opened, with
    /// `place` in front: the phone fills or shrinks the stream, shows another
    /// page or another stream, or the stream has no sound any more. One that
    /// fills the phone may have come over any page of its tab.
    pub(super) fn follow(&self, model: &ShellModel, place: Place) {
        let Some(open) = self.now() else {
            return;
        };
        let is_seen = (open.is_filled || place == Place::Room)
            && Whole::of(model).is_none()
            && lost_in_front(model).is_none()
            && is_filled(model) == open.is_filled;
        let sound = OwnRoom::of(model).and_then(|own| StageSound::of(model, &own));
        if !is_seen || sound.is_none_or(|sound| sound.stream != open.stream) {
            self.fold();
        }
    }

    /// Folds it up. Whether it was open.
    pub(super) fn fold(&self) -> bool {
        let was_open = self.now.get_untracked().is_some();
        if was_open {
            self.now.set(None);
        }
        was_open
    }

    /// [`Self::fold`] as the answer to "back".
    pub(super) fn fold_by_back(&self) -> bool {
        let was_open = self.fold();
        if was_open {
            self.by_back.store(true, Ordering::Relaxed);
        }
        was_open
    }

    /// Whether "back" folded it up. It is said once.
    pub(super) fn takes_back(&self) -> bool {
        self.by_back.swap(false, Ordering::Relaxed)
    }
}
