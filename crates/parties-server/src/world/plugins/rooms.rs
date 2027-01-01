//! Who comes into the voice channels of a plugin and leaves them, and a
//! channel that goes.
//!
//! A plugin asks who is in a channel and is told of every change after the
//! answer. For that nobody keeps a list of what it knows: the answer and the
//! changes come from the same thread, in the order they happen.

use parties_perm::{ChannelId, UserId};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::{Member, Passage, Presence};
use parties_proto::ids::SessionId;
use parties_proto::names;

use super::super::World;
use crate::plugins::{Ear, News, RunState};

impl World {
    /// The session of somebody sits elsewhere than before, or nowhere: tells
    /// the sessions that see it, and the plugins that are on there.
    pub(in crate::world) fn seat_changed(
        &mut self,
        session: SessionId,
        from: Option<ChannelId>,
        to: Option<ChannelId>,
    ) {
        self.emit_voice(session, from, to);
        for room in from.into_iter().chain(to) {
            self.room_changed(room);
        }
        let Some(user) = self.session_user(session).filter(|_| from != to) else {
            return;
        };
        // Whoever is there with another device has not gone, and has not come.
        if let Some(left) = from.filter(|room| self.devices_in(*room, user) == 0) {
            self.tell_plugins(left, user, Passage::Left);
        }
        if let Some(joined) = to.filter(|room| self.devices_in(*room, user) == 1) {
            self.tell_plugins(joined, user, Passage::Joined);
        }
    }

    /// With how many sessions somebody is in a voice channel.
    pub(super) fn devices_in(&self, room: ChannelId, user: UserId) -> usize {
        let sessions = self.rooms.get(&room).into_iter().flatten();
        let theirs = sessions.filter(|session| self.session_user(**session) == Some(user));
        theirs.count()
    }

    fn tell_plugins(&mut self, room: ChannelId, user: UserId, passage: fn(Presence) -> Passage) {
        let on = self.plugins_on_for(room);
        let ears: Vec<Ear> = on.filter_map(|plugin| self.ear_of(plugin)).collect();
        if ears.is_empty() {
            return;
        }
        let presence = Presence {
            channel: room.0,
            member: Member {
                id: user.0,
                name: self.name_of(user),
            },
        };
        for ear in ears {
            // Nobody who comes or goes is too much for a plugin.
            let _ = ear.hear(News::Passed(passage(presence.clone())));
        }
    }

    fn plugins_on_for(&self, channel: ChannelId) -> impl Iterator<Item = &PluginId> {
        let plugins = self.d.plugins.values();
        let on = plugins.filter(move |plugin| plugin.channels.contains(&channel));
        on.map(|plugin| &plugin.id)
    }

    pub(super) fn ear_of(&self, plugin: &PluginId) -> Option<Ear> {
        match self.run_state(plugin)? {
            RunState::Running { ear, .. } => Some(ear.clone()),
            RunState::Preparing | RunState::Failed { .. } => None,
        }
    }

    /// The name somebody goes by, or went by: whoever is removed leaves their
    /// room when they are no member any more. Empty when the database fails.
    pub(super) fn name_of(&mut self, user: UserId) -> String {
        if let Some(member) = self.d.members.get(&user) {
            return names::shown(&member.display_name, &member.nickname).to_owned();
        }
        let former = self.read(|storage| storage.former_names(&[user]));
        former.unwrap_or_default().remove(&user).unwrap_or_default()
    }

    /// Forgets a channel, and what runs there. The plugins that were on for it
    /// are to ask again where they are.
    pub(in crate::world) fn forget_channel(&mut self, channel: ChannelId) {
        let there = self.activities_where(|activity| activity.channel == channel);
        self.activities_gone(&there, None);
        self.d.channels.remove(&channel);
        let were_on: Vec<PluginId> = self.plugins_on_for(channel).cloned().collect();
        for plugin in were_on {
            if let Some(plugin) = self.d.plugins.get_mut(&plugin) {
                plugin.channels.remove(&channel);
            }
            self.plugin_configured(&plugin);
        }
    }

    /// The settings of a plugin are others, or its channels: it is told.
    pub(super) fn plugin_configured(&mut self, plugin: &PluginId) {
        if let Some(desk) = &mut self.plugins {
            desk.runs.configured(plugin);
        }
    }
}
