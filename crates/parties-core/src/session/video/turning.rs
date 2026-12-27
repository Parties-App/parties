//! Another camera for the share that runs, as the session sees it
//! ([`crate::video::turning`] has the source).

use super::VideoReply;
use crate::session::task::SessionTask;
use crate::session::wire::Live;
use crate::video::turning::Turned;
use crate::video::{ShareKind, ShareSource, SourceError, VideoError};

impl SessionTask {
    /// Tells the camera that is shared to go over to `source`.
    pub(super) fn video_turn(&mut self, source: ShareSource, reply: VideoReply) {
        if source.kind() != ShareKind::Camera {
            let error = SourceError::Unavailable("only a camera is turned to");
            self.video.answers.push((reply, Err(error.into())));
            return;
        }
        let running = self.video.slots[ShareKind::Camera.index()].running.as_ref();
        let Some(turn) = running.and_then(|running| running.turn.as_ref()) else {
            self.video
                .answers
                .push((reply, Err(VideoError::NotSharing)));
            return;
        };
        if let Err(reply) = turn.ask(source, reply) {
            self.video.answers.push((reply, Err(VideoError::Busy)));
        }
    }

    /// The pipeline of a share has something to tell: a new format, or
    /// that its camera has turned.
    pub(in crate::session) fn video_woken(&mut self, live: &mut Live) {
        self.video_announce(live);
        self.video_turned();
    }

    /// The share ends, and whoever waits for it hears so: a turn that had
    /// ended before, how it did.
    pub(super) fn video_answer_ended(&mut self, kind: ShareKind) {
        self.video_turned();
        self.video.answer_share(kind, Err(VideoError::Stopped));
    }

    /// The camera that is shared has turned, or could not.
    fn video_turned(&mut self) {
        let slot = &mut self.video.slots[ShareKind::Camera.index()];
        let Some(running) = &slot.running else {
            return;
        };
        let Some(Turned {
            source,
            result,
            reply,
        }) = running.turn.as_ref().and_then(|turn| turn.turned())
        else {
            return;
        };
        if result.is_ok() {
            if let Some((shared, _)) = &mut slot.wanted {
                *shared = source;
            }
            self.video.stale = true;
        }
        self.video
            .answers
            .push((reply, result.map_err(VideoError::Source)));
    }
}
