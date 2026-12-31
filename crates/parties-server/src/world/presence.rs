//! What ends with a session, and the presence the directory shows for a
//! member.

use parties_perm::{Timestamp, UserId};
use parties_proto::codes::CloseCode;
use parties_proto::ids::{AttachmentId, SessionId};
use parties_proto::v2;

use super::{Scope, World};
use crate::bounds::PRESENCE_OFFLINE_GRACE_MS;
use crate::outcome::SessionClose;

impl World {
    /// Forgets a session: it leaves voice, and its member goes offline
    /// after the grace period when it was the last one.
    pub(super) fn drop_session(&mut self, id: SessionId) {
        if !self.sessions.contains_key(&id) {
            return;
        }
        // The session that ends is not told how it ended.
        let mark = self.outbox.mark();
        self.leave_voice(id);
        self.outbox.exclude_since(mark, id);
        self.pages_of_gone(id);
        let Some(session) = self.sessions.remove(&id) else {
            return;
        };
        let user = session.user;
        let now = self.now;
        // The last local session of a member ends what it granted. Nobody
        // is left to tell: a member with a local session had no other.
        if session.local
            && !self
                .sessions
                .values()
                .any(|other| other.local && other.user == user)
            && self.local.remove(&user)
        {
            self.touch_perms(Scope::one(user), Scope::All);
        }
        // The upload streams of the session ended with it.
        let carried: Vec<AttachmentId> = self
            .carried
            .iter()
            .filter(|(_, session)| **session == id)
            .map(|(upload, _)| *upload)
            .collect();
        for upload in carried {
            self.release_upload(upload);
        }
        let Some(online) = self.online.get_mut(&user) else {
            return;
        };
        online.sessions.retain(|held| *held != id);
        if online.sessions.is_empty() {
            online.offline_at = Some(Timestamp(now.0.saturating_add(PRESENCE_OFFLINE_GRACE_MS)));
            self.deadline = None;
            // "Last seen" is the moment the last session ended, not the
            // moment the directory shows it.
            if let Some(mut member) = self.d.members.get(&user).cloned() {
                member.last_seen_at = Some(now);
                // A failure is recorded in the outcome; the session is gone
                // either way.
                let _ = self.store_member(member, None);
            }
        } else {
            self.refresh_presence(user);
        }
    }

    /// Forgets a session and asks the network part to close it.
    pub(super) fn close_session(&mut self, id: SessionId, code: CloseCode) {
        if self.sessions.contains_key(&id) {
            self.drop_session(id);
            self.closes.push(SessionClose { session: id, code });
        }
    }

    /// The presence the directory shows for a member: the most present of
    /// their sessions. A member whose last session just ended, or whose
    /// first session is being registered, is shown as recorded.
    pub(super) fn presence_of(&self, user: UserId) -> v2::Presence {
        let Some(online) = self.online.get(&user) else {
            return v2::Presence::Offline;
        };
        let connected = most_present(
            online
                .sessions
                .iter()
                .filter_map(|id| self.sessions.get(id))
                .map(|session| session.presence),
        );
        if connected == v2::Presence::Offline {
            online.shown
        } else {
            connected
        }
    }

    /// Announces a member's presence when it is not what the directory
    /// shows.
    pub(super) fn refresh_presence(&mut self, user: UserId) {
        let presence = self.presence_of(user);
        if let Some(online) = self.online.get_mut(&user)
            && online.shown != presence
        {
            online.shown = presence;
            self.emit_presence(user);
        }
    }
}

/// The most present of several presences: online before idle before do not
/// disturb. A member without a session is offline.
fn most_present(presences: impl Iterator<Item = v2::Presence>) -> v2::Presence {
    let rank = |presence: v2::Presence| match presence {
        v2::Presence::Online => 3,
        v2::Presence::Idle => 2,
        v2::Presence::DoNotDisturb => 1,
        v2::Presence::Offline | v2::Presence::Unspecified => 0,
    };
    presences
        .max_by_key(|presence| rank(*presence))
        .unwrap_or(v2::Presence::Offline)
}
