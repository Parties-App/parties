//! The sound of the stream on the stage, for this user alone. This is the one
//! place on the phone that reads how loud that is and whether it is muted, and
//! that changes either; all others are handed a [`StageSound`].

use lurq::app::{
    events::MouseEvent,
    window::{Haptic, WindowHandle},
};

use super::{
    own_room::{OwnRoom, key_of},
    voice_strip::felt,
};
use crate::{commands::Command, model::StreamName, view_model::ShellModel};

/// How the watched stream is heard, as it was when it was looked at.
#[derive(Clone, PartialEq)]
pub(super) struct StageSound {
    model: ShellModel,
    pub(super) stream: StreamName,
    /// In percent, up to [`StreamView::VOLUME_MAX`](crate::model::StreamView::VOLUME_MAX).
    pub(super) volume: i32,
    pub(super) is_muted: bool,
}

impl StageSound {
    /// The sound of what is watched in `own`; none where nothing is, or
    /// where it has none.
    pub(super) fn of(model: &ShellModel, own: &OwnRoom) -> Option<Self> {
        let watched = own.watched()?;
        watched.view.has_sound.then(|| Self {
            model: model.clone(),
            stream: key_of(watched.stream),
            volume: watched.view.volume,
            is_muted: watched.view.muted,
        })
    }

    /// Makes the stream so loud, in percent. The phone shows it at once, and
    /// does not wait for the answer.
    pub(super) fn set_volume(&self, percent: i32) {
        let volume = self.model.stream_volume_signal(self.stream);
        volume.set(percent);
        let sets = Command::SetStreamVolume(self.stream, percent);
        self.model.dispatch(sets);
    }

    /// The handler of what mutes the stream, or lets it be heard again.
    pub(super) fn toggles_mute(
        &self,
        window: &WindowHandle,
    ) -> impl Fn(MouseEvent) + Send + Sync + 'static {
        let mutes = Command::SetStreamMuted(self.stream, !self.is_muted);
        felt(&self.model, window, mutes, Haptic::Selection)
    }
}
