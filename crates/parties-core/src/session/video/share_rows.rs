//! The rows of what the user shares, and what the voice room hears of them:
//! that their own camera is on ([`crate::audio::stay`]).

use crate::session::task::SessionTask;
use crate::state::{Change, Row};
use crate::video::share::Phase;
use crate::video::{Share, ShareKind, SharePhase};

impl SessionTask {
    /// Builds the rows of the shares, and names the ones that changed.
    pub(super) fn video_share_rows(&mut self) {
        let was_on = self.shows_the_camera();
        for kind in ShareKind::ALL {
            let slot = &self.video.slots[kind.index()];
            let share = match (&slot.wanted, slot.machine.is_active()) {
                (Some((source, settings)), true) => Some(Share {
                    kind,
                    source: source.clone(),
                    settings: *settings,
                    applied: slot.applied,
                    phase: match slot.machine.phase() {
                        Phase::Live { .. } => SharePhase::Live,
                        _ => SharePhase::Starting,
                    },
                    track_id: slot.machine.track(),
                    sound: slot.sound_state(),
                    keeping_up: slot.lag.state(),
                }),
                _ => None,
            };
            match share {
                Some(share) => {
                    if let Ok(Some(row)) = self.state.shares.upsert(kind, share) {
                        self.batch.push(Change::Share(Row::Upserted(kind, row)));
                    }
                }
                None => {
                    if self.state.shares.remove(kind) {
                        self.batch.push(Change::Share(Row::Removed(kind)));
                    }
                }
            }
        }
        // Every end of a share takes its row, whatever ended it. Another
        // camera changes the row and leaves it live.
        let is_on = self.shows_the_camera();
        if is_on != was_on {
            let room = self.video.channel.filter(|_| is_on);
            self.shared.audio.own_camera(self.id, room);
        }
    }

    /// Whether the camera of the user is live in the room.
    fn shows_the_camera(&self) -> bool {
        let camera = self.state.shares.get(ShareKind::Camera);
        camera.is_some_and(|share| share.phase == SharePhase::Live)
    }
}
