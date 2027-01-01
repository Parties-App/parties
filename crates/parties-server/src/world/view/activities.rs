//! What the sessions are told of plugins and their activities: those whose
//! client has the feature, and of the channels they see.

use parties_perm::{ChannelId, UserId};
use parties_proto::ids::SessionId;
use parties_proto::v2::{self, event::Body};

use super::super::World;
use super::SessionView;
use crate::ids::ActivityId;
use crate::plugins::KeptActivity;

impl World {
    /// The plugins that run, for this view.
    pub(super) fn plugins_for(&self, view: &SessionView) -> Vec<v2::Plugin> {
        self.running_plugins(|_| true, |channel| view.sees(channel))
    }

    /// What a session is told of the plugins once it sees these channels as
    /// well: those that work in one of them, each with all its channels.
    pub(super) fn plugins_in(&self, gained: &[ChannelId], session: SessionId) -> Vec<Body> {
        let Some(session) = self.sessions.get(&session).filter(|one| one.told.plugins) else {
            return Vec::new();
        };
        let plugins = self.running_plugins(
            |channels| gained.iter().any(|channel| channels.contains(channel)),
            |channel| session.view.sees(channel),
        );
        let changed = plugins.into_iter().map(|plugin| v2::PluginChanged {
            plugin: Some(plugin),
        });
        changed.map(Body::PluginChanged).collect()
    }

    fn wire_activity(&self, activity: &KeptActivity) -> v2::Activity {
        v2::Activity {
            id: activity.id.0,
            plugin_id: activity.plugin.to_string(),
            channel_id: activity.channel.0,
            started_by: activity.started_by.0,
            status: self.activity_status(activity.id),
        }
    }

    fn told_of(&self, activity: &KeptActivity) -> Vec<SessionId> {
        let seeing = self.seeing(activity.channel).into_iter();
        let knows = |id: &SessionId| self.sessions.get(id).is_some_and(|one| one.told.plugins);
        seeing.filter(knows).collect()
    }

    fn activity_started(&self, activity: &KeptActivity) -> Body {
        Body::ActivityStarted(v2::ActivityStarted {
            activity: Some(self.wire_activity(activity)),
            party_time_ms: self.party_time(),
        })
    }

    /// What a session is told of the activities in a channel that became visible
    /// to it.
    pub(super) fn activities_in(&self, channel: ChannelId, session: SessionId) -> Vec<Body> {
        if !self
            .sessions
            .get(&session)
            .is_some_and(|one| one.told.plugins)
        {
            return Vec::new();
        }
        let activities = self.d.activities.values();
        let there = activities.filter(|activity| activity.channel == channel);
        there
            .map(|activity| self.activity_started(activity))
            .collect()
    }

    pub(in crate::world) fn emit_activity_started(&mut self, activity: ActivityId) {
        if let Some(activity) = self.d.activities.get(&activity) {
            let (event, told) = (self.activity_started(activity), self.told_of(activity));
            self.outbox.push(event, told);
        }
    }

    /// The line of an activity is another one, or gone.
    pub(in crate::world) fn emit_activity_updated(&mut self, activity: ActivityId) {
        let Some(activity) = self.d.activities.get(&activity) else {
            return;
        };
        let event = Body::ActivityUpdated(v2::ActivityUpdated {
            activity_id: activity.id.0,
            status: self.activity_status(activity.id),
            party_time_ms: self.party_time(),
        });
        let told = self.told_of(activity);
        self.outbox.push(event, told);
    }

    /// An activity is over, and the world has it no more. Whoever saw its
    /// channel go was told with that.
    pub(in crate::world) fn emit_activity_ended(
        &mut self,
        activity: &KeptActivity,
        by: Option<UserId>,
    ) {
        let event = Body::ActivityEnded(v2::ActivityEnded {
            activity_id: activity.id.0,
            ended_by: by.map_or(0, |by| by.0),
        });
        let told = self.told_of(activity);
        self.outbox.push(event, told);
    }

    /// The activities in the channels of a view. None on a server without
    /// plugins, which leaves those of before as they are.
    pub(super) fn activities_for(&self, view: &SessionView) -> Vec<v2::Activity> {
        if self.plugins.is_none() {
            return Vec::new();
        }
        let activities = self.d.activities.values();
        let seen = activities.filter(|activity| view.sees(activity.channel));
        seen.map(|activity| self.wire_activity(activity)).collect()
    }
}
