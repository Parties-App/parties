//! Brings what the sessions were told in line with what their members may do
//! now.

use std::collections::BTreeSet;

use parties_perm::{ChannelId, Permissions, RoleLimits, UserId};
use parties_proto::ids::{SessionId, TrackId};
use parties_proto::v2::{self, event::Body};

use super::super::access::Perm;
use super::super::{Scope, World};
use super::{
    Groups, permissions_updated, publish_permission, wire_channel, wire_track, wire_voice_state,
};
use crate::model::{ChannelKind, ChannelState};

/// What reconciling found for one session.
struct Difference {
    session: SessionId,
    server: Permissions,
    limits: RoleLimits,
    gained: Vec<(ChannelId, Permissions)>,
    lost: Vec<ChannelId>,
    changed: Vec<(ChannelId, Permissions)>,
}

impl World {
    /// Brings the sessions of `members` in line with the permissions they
    /// have now in `channels`.
    ///
    /// First what a lost permission means for voice
    /// (`docs/architecture/05-permissions-and-roles.md` section 7.5): a
    /// session that lost `ViewChannel` or `Connect` in its voice channel
    /// leaves it, and a track whose permission is gone is unpublished. Then
    /// the views: channels that became visible or stopped being visible,
    /// and changed permissions and limits.
    ///
    /// `updated` names channels whose content changed in the same step,
    /// typically their overwrites. The sessions that still see such a
    /// channel get it once more; a session that just lost it gets only its
    /// deletion, and one that just gained it gets it as a new channel.
    pub(in crate::world) fn reconcile(
        &mut self,
        members: &Scope<UserId>,
        channels: &Scope<ChannelId>,
        updated: &[ChannelId],
    ) {
        let now = self.now;
        let affected: Vec<SessionId> = self
            .sessions
            .iter()
            .filter(|(_, session)| members.contains(&session.user))
            .map(|(id, _)| *id)
            .collect();

        for id in &affected {
            self.revoke_voice(*id, channels);
            self.revoke_pages(*id, channels);
        }

        let mut differences = Vec::new();
        for id in &affected {
            let Some(session) = self.sessions.get(id) else {
                continue;
            };
            let Some(member) = self.d.members.get(&session.user) else {
                continue;
            };
            let perm = Perm::new(&self.d, self.everyone, &self.local, member);
            let mut difference = Difference {
                session: *id,
                server: perm.server_wide(now),
                limits: perm.limits(),
                gained: Vec::new(),
                lost: Vec::new(),
                changed: Vec::new(),
            };
            let mut compare = |channel: &ChannelState| {
                let held = perm.in_channel(channel, now);
                let visible = held.contains(Permissions::VIEW_CHANNEL);
                match (session.view.channels.get(&channel.id), visible) {
                    (None, true) => difference.gained.push((channel.id, held)),
                    (Some(_), false) => difference.lost.push(channel.id),
                    (Some(told), true) if *told != held => {
                        difference.changed.push((channel.id, held));
                    }
                    _ => {}
                }
            };
            match channels {
                Scope::All => self.d.channels.values().for_each(&mut compare),
                Scope::Some(set) => set
                    .iter()
                    .filter_map(|channel| self.d.channels.get(channel))
                    .for_each(&mut compare),
            }
            differences.push(difference);
        }

        // Channels no longer visible. The receiver drops all that is in them.
        let mut groups = Groups::default();
        for difference in &differences {
            let Some(session) = self.sessions.get_mut(&difference.session) else {
                continue;
            };
            for channel in &difference.lost {
                session.view.channels.remove(channel);
                groups.add(
                    difference.session,
                    Body::ChannelDeleted(v2::ChannelDeleted {
                        channel_id: channel.0,
                    }),
                );
            }
        }
        self.outbox.push_groups(groups);
        self.emit_channels_updated(updated);

        // Channels that became visible, categories first, then what is
        // going on in them.
        let mut created = Groups::default();
        let mut activity = Groups::default();
        for difference in &differences {
            let Some(session) = self.sessions.get_mut(&difference.session) else {
                continue;
            };
            for (channel, held) in &difference.gained {
                session.view.channels.insert(*channel, *held);
            }
            let mut gained: Vec<&ChannelState> = difference
                .gained
                .iter()
                .filter_map(|(channel, _)| self.d.channels.get(channel))
                .collect();
            gained.sort_by_key(|channel| (channel.kind != ChannelKind::Category, channel.id));
            for channel in gained {
                created.add(
                    difference.session,
                    Body::ChannelCreated(v2::ChannelCreated {
                        channel: Some(wire_channel(channel, &session.view)),
                    }),
                );
            }
        }
        for difference in &differences {
            for (channel, _) in &difference.gained {
                for id in self.rooms.get(channel).into_iter().flatten() {
                    if let Some(session) = self.sessions.get(id) {
                        activity.add(
                            difference.session,
                            Body::VoiceStateUpdated(v2::VoiceStateUpdated {
                                state: Some(wire_voice_state(*id, session, channel.0)),
                            }),
                        );
                    }
                }
                for track in self
                    .tracks
                    .values()
                    .filter(|track| track.channel == *channel)
                {
                    activity.add(
                        difference.session,
                        Body::TrackPublished(v2::TrackPublished {
                            track: Some(wire_track(track)),
                        }),
                    );
                }
                for one in self.activities_in(*channel, difference.session) {
                    activity.add(difference.session, one);
                }
            }
            let gained: Vec<_> = difference
                .gained
                .iter()
                .map(|(channel, _)| *channel)
                .collect();
            for plugin in self.plugins_in(&gained, difference.session) {
                activity.add(difference.session, plugin);
            }
        }
        self.outbox.push_groups(created);
        self.outbox.push_groups(activity);

        // What else looks different to a session whose view changed: the
        // channels inside a category that appeared or disappeared, and the
        // channel references of the settings.
        let mut updated = Groups::default();
        let mut settings = Groups::default();
        for difference in &differences {
            let Some(session) = self.sessions.get(&difference.session) else {
                continue;
            };
            let turned: BTreeSet<ChannelId> = difference
                .gained
                .iter()
                .map(|(channel, _)| *channel)
                .chain(difference.lost.iter().copied())
                .collect();
            if turned.is_empty() {
                continue;
            }
            let gained: BTreeSet<ChannelId> = difference
                .gained
                .iter()
                .map(|(channel, _)| *channel)
                .collect();
            let inside: Vec<v2::Channel> = session
                .view
                .channels
                .keys()
                .filter(|channel| !gained.contains(channel))
                .filter_map(|channel| self.d.channels.get(channel))
                .filter(|channel| {
                    channel
                        .parent
                        .is_some_and(|parent| turned.contains(&parent))
                })
                .map(|channel| wire_channel(channel, &session.view))
                .collect();
            if !inside.is_empty() {
                updated.add(
                    difference.session,
                    Body::ChannelUpdated(v2::ChannelUpdated { channels: inside }),
                );
            }
            if self
                .d
                .settings
                .default_channel
                .is_some_and(|channel| turned.contains(&channel))
            {
                settings.add(
                    difference.session,
                    Body::ServerUpdated(v2::ServerUpdated {
                        settings: Some(self.wire_settings(&session.view)),
                        owner_id: 0,
                    }),
                );
            }
        }
        self.outbox.push_groups(updated);
        self.outbox.push_groups(settings);

        // Permissions and limits.
        let mut permissions = Groups::default();
        for difference in differences {
            let Some(session) = self.sessions.get_mut(&difference.session) else {
                continue;
            };
            let view = &mut session.view;
            let told: Vec<(ChannelId, Permissions)> = difference
                .gained
                .iter()
                .chain(&difference.changed)
                .copied()
                .collect();
            if told.is_empty()
                && view.server == difference.server
                && view.limits == difference.limits
            {
                continue;
            }
            view.server = difference.server;
            view.limits = difference.limits;
            for (channel, held) in &difference.changed {
                view.channels.insert(*channel, *held);
            }
            permissions.add(
                difference.session,
                permissions_updated(view.server, &view.limits, &told),
            );
        }
        self.outbox.push_groups(permissions);
    }

    /// What a lost permission means for the voice state of one session.
    fn revoke_voice(&mut self, id: SessionId, channels: &Scope<ChannelId>) {
        let now = self.now;
        let Some(session) = self.sessions.get(&id) else {
            return;
        };
        let Some(seat) = &session.seat else {
            return;
        };
        if !channels.contains(&seat.channel) {
            return;
        }
        let held = match (
            self.d.channels.get(&seat.channel),
            self.d.members.get(&session.user),
        ) {
            (Some(channel), Some(member)) => {
                Perm::new(&self.d, self.everyone, &self.local, member).in_channel(channel, now)
            }
            _ => Permissions::EMPTY,
        };
        if !held.contains(Permissions::VIEW_CHANNEL | Permissions::CONNECT) {
            self.leave_voice(id);
            return;
        }
        let revoked: Vec<TrackId> = session
            .tracks
            .iter()
            .filter_map(|track| self.tracks.get(track))
            .filter(|track| !held.contains(publish_permission(track.kind)))
            .map(|track| track.id)
            .collect();
        for track in revoked {
            self.unpublish(track);
        }
    }
}
