//! What goes from the mirror together with something else: a channel takes
//! what was in it, a session that left voice its tracks.

use std::sync::Arc;

use super::SessionState;
use super::change::{Change, Row};

impl SessionState {
    /// A channel is gone, or the member may no longer view it: everything
    /// the mirror holds about it goes with it. A member is never told what
    /// happens in a channel it cannot view, so nothing else would remove
    /// these rows.
    pub(super) fn channel_deleted(&mut self, channel_id: u64, changes: &mut Vec<Change>) {
        if self.channels.remove(channel_id) {
            changes.push(Change::Channel(Row::Removed(channel_id)));
        }
        let activities = &self.plugins.activities;
        let activities = activities.ids_where(|activity| activity.channel_id == channel_id);
        self.drop_activities(&activities, changes);
        self.plugins_leave(channel_id, changes);
        let sessions = self
            .voice_states
            .ids_where(|state| state.channel_id == channel_id);
        self.drop_voice_states(&sessions, changes);
        let tracks = self
            .tracks
            .ids_where(|track| track.channel_id == channel_id);
        self.drop_tracks(&tracks, changes);
        if self.read_states.remove(channel_id) {
            changes.push(Change::ReadState(Row::Removed(channel_id)));
        }
        if self.channel_permissions.contains_key(&channel_id) {
            Arc::make_mut(&mut self.channel_permissions).remove(&channel_id);
            changes.push(Change::Permissions);
        }
    }

    /// Sessions left voice: their states go, and the tracks they
    /// published.
    pub(super) fn drop_voice_states(&mut self, sessions: &[u64], changes: &mut Vec<Change>) {
        for &session_id in sessions {
            if self.voice_states.remove(session_id) {
                changes.push(Change::VoiceState(Row::Removed(session_id)));
            }
            let tracks = self
                .tracks
                .ids_where(|track| track.session_id == session_id);
            self.drop_tracks(&tracks, changes);
        }
    }

    pub(super) fn drop_tracks(&mut self, tracks: &[u32], changes: &mut Vec<Change>) {
        for &track_id in tracks {
            if self.tracks.remove(track_id) {
                changes.push(Change::Track(Row::Removed(track_id)));
            }
        }
    }
}
