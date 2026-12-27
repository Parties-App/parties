//! What a session without a connection answers.

use super::VideoCommand;
use crate::session::task::SessionTask;
use crate::video::VideoError;

impl SessionTask {
    /// Nothing is shared or watched without a connection.
    pub(super) fn video_away(&mut self, command: VideoCommand) {
        let reply = match command {
            VideoCommand::Share { camera, reply, .. } => {
                if let Some(camera) = camera {
                    // It runs still, and is let go of.
                    self.video_retire(camera);
                }
                reply
            }
            VideoCommand::Stop { reply, .. }
            | VideoCommand::Turn { reply, .. }
            | VideoCommand::Watch { reply, .. }
            | VideoCommand::Unwatch { reply, .. }
            | VideoCommand::Pictures { reply, .. }
            | VideoCommand::Music { reply, .. }
            | VideoCommand::StopMusic { reply } => reply,
            // What the caller shows is remembered with or without a
            // connection; it has no answer.
            VideoCommand::Previews { tracks } => {
                self.video.previews.show(tracks);
                return;
            }
        };
        self.video
            .answers
            .push((reply, Err(VideoError::NotConnected)));
    }
}
