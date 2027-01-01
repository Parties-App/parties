//! What a client knows, kept current from the events it is sent.

use std::collections::BTreeMap;

use parties_proto::plugins::{check_activity, check_plugin};
use parties_proto::v2::{self, event};

/// What one client knows: the snapshot it got, with every event applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror {
    pub user: u64,
    pub seq: u64,
    pub settings: v2::ServerSettings,
    pub owner: u64,
    pub roles: BTreeMap<u64, v2::Role>,
    pub channels: BTreeMap<u64, v2::Channel>,
    pub server_permissions: u64,
    pub channel_permissions: BTreeMap<u64, u64>,
    pub limits: v2::RoleLimits,
    pub open_reports: u32,
    pub plugins: BTreeMap<String, v2::Plugin>,
    pub activities: BTreeMap<u64, v2::Activity>,
    pub voice: BTreeMap<u64, v2::VoiceState>,
    pub tracks: BTreeMap<u32, v2::Track>,
    pub members: BTreeMap<u64, v2::Member>,
    /// The chat messages the client saw being posted, by channel and id,
    /// as the events since then left them. A snapshot carries none.
    pub messages: BTreeMap<u64, BTreeMap<u64, v2::Message>>,
    /// Every event the client was sent, in order.
    pub events: Vec<v2::Event>,
}

/// A message without what a client cannot keep current from events: the
/// copy of the message it answers, and the order of its reactions.
pub fn comparable(mut message: v2::Message) -> v2::Message {
    if let Some(reply) = &mut message.reply_to {
        *reply = v2::ReplyReference {
            message_id: reply.message_id,
            ..Default::default()
        };
    }
    message.reactions.sort_by(|a, b| a.emoji.cmp(&b.emoji));
    message
}

/// "Last seen" is not kept in sync by events when the setting that shows
/// it changes, so the mirror does not compare it.
fn without_last_seen(mut member: v2::Member) -> v2::Member {
    member.last_seen_at_ms = 0;
    member
}

impl Mirror {
    pub fn from_ready(ready: &v2::Ready) -> Self {
        let mirror = Self {
            user: ready
                .me
                .as_ref()
                .expect("the snapshot names its member")
                .user_id,
            seq: ready.seq,
            settings: ready
                .settings
                .clone()
                .expect("the snapshot has the settings"),
            owner: ready.owner_id,
            roles: ready
                .roles
                .iter()
                .map(|role| (role.id, role.clone()))
                .collect(),
            channels: ready
                .channels
                .iter()
                .map(|channel| (channel.id, channel.clone()))
                .collect(),
            server_permissions: ready.server_permissions,
            channel_permissions: ready
                .channel_permissions
                .iter()
                .map(|entry| (entry.channel_id, entry.permissions))
                .collect(),
            limits: ready.limits.expect("the snapshot has the limits"),
            open_reports: ready.open_reports,
            plugins: ready
                .plugins
                .iter()
                .map(|plugin| (plugin.id.clone(), plugin.clone()))
                .collect(),
            activities: ready
                .activities
                .iter()
                .map(|activity| (activity.id, activity.clone()))
                .collect(),
            voice: ready
                .voice_states
                .iter()
                .map(|state| (state.session_id, state.clone()))
                .collect(),
            tracks: ready
                .tracks
                .iter()
                .map(|track| (track.id, *track))
                .collect(),
            members: ready
                .members
                .iter()
                .map(|member| (member.user_id, without_last_seen(member.clone())))
                .collect(),
            messages: BTreeMap::new(),
            events: Vec::new(),
        };
        mirror.check_references();
        mirror
    }

    /// Nothing the client holds names a channel it does not know.
    fn check_references(&self) {
        for channel in self.channels.values() {
            self.known_or_none(channel.parent_id, "the parent of a channel");
        }
        self.known_or_none(self.settings.default_channel_id, "the default channel");
        for state in self.voice.values() {
            self.known(state.channel_id, "the channel of a voice state");
        }
        for track in self.tracks.values() {
            self.known(track.channel_id, "the channel of a track");
        }
        for activity in self.activities.values() {
            self.takes_activity(activity);
        }
        for plugin in self.plugins.values() {
            self.takes_plugin(plugin);
        }
        assert_eq!(
            self.channel_permissions.keys().collect::<Vec<_>>(),
            self.channels.keys().collect::<Vec<_>>(),
            "permissions are told for exactly the channels the client knows"
        );
    }

    /// A client leaves out a plugin that breaks a rule of the protocol.
    fn takes_plugin(&self, plugin: &v2::Plugin) {
        assert_eq!(check_plugin(plugin), Ok(()), "{}", plugin.id);
        for channel in &plugin.channel_ids {
            self.known(*channel, "a channel of a plugin");
        }
    }

    /// The same of an activity, its line included.
    fn takes_activity(&self, activity: &v2::Activity) {
        assert_eq!(check_activity(activity), Ok(()), "{}", activity.id);
        self.known(activity.channel_id, "the channel of an activity");
    }

    fn known(&self, channel: u64, what: &str) {
        assert!(
            self.channels.contains_key(&channel),
            "{what} is channel {channel}, which user {} was never told about",
            self.user
        );
    }

    fn known_or_none(&self, channel: u64, what: &str) {
        if channel != 0 {
            self.known(channel, what);
        }
    }

    /// Applies one event the way a client does, and refuses one that
    /// mentions a channel the client was never told about.
    pub fn apply(&mut self, event: &v2::Event) {
        assert!(
            event.seq > self.seq,
            "event {} does not come after {}",
            event.seq,
            self.seq
        );
        self.seq = event.seq;
        self.events.push(event.clone());
        match event.body.as_ref().expect("an event has a body") {
            event::Body::MemberJoined(joined) => {
                let member = joined.member.clone().expect("a member");
                self.members
                    .insert(member.user_id, without_last_seen(member));
            }
            event::Body::MemberUpdated(updated) => {
                let member = updated.member.clone().expect("a member");
                self.members
                    .insert(member.user_id, without_last_seen(member));
            }
            event::Body::MemberLeft(left) => {
                assert_ne!(left.user_id, self.user, "nobody is told that they left");
                // What they wrote stays, and names them by the same id.
                self.members.remove(&left.user_id);
            }
            event::Body::PresenceUpdated(presence) => {
                let member = self
                    .members
                    .get_mut(&presence.user_id)
                    .expect("presence of a known member");
                member.presence = presence.presence;
            }
            event::Body::PermissionsUpdated(permissions) => {
                self.server_permissions = permissions.server_permissions;
                self.limits = permissions.limits.expect("limits");
                for entry in &permissions.channel_permissions {
                    self.known(entry.channel_id, "a channel of PermissionsUpdated");
                    self.channel_permissions
                        .insert(entry.channel_id, entry.permissions);
                }
            }
            event::Body::VoiceStateUpdated(updated) => {
                let state = updated.state.clone().expect("a voice state");
                if state.channel_id == 0 {
                    self.voice.remove(&state.session_id);
                } else {
                    self.known(state.channel_id, "the channel of a voice state");
                    self.voice.insert(state.session_id, state);
                }
            }
            event::Body::TrackPublished(published) => {
                let track = published.track.expect("a track");
                self.known(track.channel_id, "the channel of a published track");
                self.tracks.insert(track.id, track);
            }
            event::Body::TrackUpdated(updated) => {
                let track = updated.track.expect("a track");
                self.known(track.channel_id, "the channel of an updated track");
                assert!(
                    self.tracks.contains_key(&track.id),
                    "an update of a known track"
                );
                self.tracks.insert(track.id, track);
            }
            event::Body::TrackUnpublished(unpublished) => {
                assert!(
                    self.tracks.remove(&unpublished.track_id).is_some(),
                    "the end of a track the client knows"
                );
            }
            event::Body::TrackPreviewChanged(changed) => {
                let track = self
                    .tracks
                    .get_mut(&changed.track_id)
                    .expect("the preview of a known track");
                assert!(
                    changed.version > track.preview_version,
                    "a preview is newer than the one before it"
                );
                track.preview_version = changed.version;
            }
            event::Body::SubscriberChanged(changed) => {
                let track = self
                    .tracks
                    .get(&changed.track_id)
                    .expect("a subscriber of a known track");
                assert_eq!(track.user_id, self.user, "only the publisher is told");
            }
            event::Body::FramesRefused(refused) => {
                let track = self
                    .tracks
                    .get(&refused.track_id)
                    .expect("refused frames of a known track");
                assert_eq!(track.user_id, self.user, "only the publisher is told");
                assert!(refused.count >= 1, "a report of at least one frame");
            }
            event::Body::ChannelCreated(created) => {
                let channel = created.channel.clone().expect("a channel");
                assert!(
                    !self.channels.contains_key(&channel.id),
                    "a channel is created once"
                );
                self.known_or_none(channel.parent_id, "the parent of a new channel");
                // The permissions follow in the next event.
                self.channel_permissions.insert(channel.id, 0);
                self.channels.insert(channel.id, channel);
            }
            event::Body::ChannelUpdated(updated) => {
                assert!(!updated.channels.is_empty());
                for channel in &updated.channels {
                    self.known(channel.id, "an updated channel");
                    self.known_or_none(channel.parent_id, "the parent of an updated channel");
                    self.channels.insert(channel.id, channel.clone());
                }
            }
            event::Body::ChannelDeleted(deleted) => {
                let id = deleted.channel_id;
                self.known(id, "a deleted channel");
                self.channels.remove(&id);
                self.channel_permissions.remove(&id);
                // With the channel goes what was in it.
                self.voice.retain(|_, state| state.channel_id != id);
                self.tracks.retain(|_, track| track.channel_id != id);
                self.activities.retain(|_, one| one.channel_id != id);
                for plugin in self.plugins.values_mut() {
                    plugin.channel_ids.retain(|channel| *channel != id);
                }
                self.messages.remove(&id);
            }
            event::Body::RoleCreated(created) => {
                let role = created.role.clone().expect("a role");
                assert!(
                    self.roles.insert(role.id, role).is_none(),
                    "a role is created once"
                );
            }
            event::Body::RoleUpdated(updated) => {
                for role in &updated.roles {
                    assert!(
                        self.roles.contains_key(&role.id),
                        "an update of a known role"
                    );
                    self.roles.insert(role.id, role.clone());
                }
            }
            event::Body::RoleDeleted(deleted) => {
                assert!(self.roles.remove(&deleted.role_id).is_some());
                // Members who had the role no longer do.
                for member in self.members.values_mut() {
                    member.role_ids.retain(|role| *role != deleted.role_id);
                }
            }
            event::Body::ServerUpdated(updated) => {
                assert!(
                    updated.settings.is_some() || updated.owner_id != 0,
                    "the event says what changed"
                );
                if let Some(settings) = &updated.settings {
                    self.settings = settings.clone();
                }
                if updated.owner_id != 0 {
                    self.owner = updated.owner_id;
                }
            }
            event::Body::JoinCodeChanged(_) => {}
            event::Body::MessageCreated(created) => {
                let message = created.message.clone().expect("a message");
                self.known(message.channel_id, "the channel of a new message");
                assert!(
                    message.reactions.is_empty(),
                    "a new message has no reactions"
                );
                assert!(
                    self.messages
                        .entry(message.channel_id)
                        .or_default()
                        .insert(message.id, message)
                        .is_none(),
                    "a message is posted once"
                );
            }
            event::Body::MessageUpdated(updated) => {
                self.known(updated.channel_id, "the channel of an updated message");
                assert!(
                    updated.edit.is_some() || updated.pinned.is_some(),
                    "the event says what changed"
                );
                if let Some(message) = self.message_mut(updated.channel_id, updated.message_id) {
                    if let Some(edit) = &updated.edit {
                        message.text.clone_from(&edit.text);
                        message.mentions.clone_from(&edit.mentions);
                        message.edited_at_ms = edit.edited_at_ms;
                    }
                    if let Some(pinned) = updated.pinned {
                        message.pinned = pinned;
                    }
                }
            }
            event::Body::MessageDeleted(deleted) => {
                self.known(deleted.channel_id, "the channel of a deleted message");
                if let Some(messages) = self.messages.get_mut(&deleted.channel_id) {
                    messages.remove(&deleted.message_id);
                }
            }
            event::Body::ReactionChanged(changed) => {
                self.known(changed.channel_id, "the channel of a reaction");
                let me = self.user;
                if let Some(message) = self.message_mut(changed.channel_id, changed.message_id) {
                    let reactions = &mut message.reactions;
                    let at = reactions
                        .iter()
                        .position(|reaction| reaction.emoji == changed.emoji);
                    match (at, changed.count) {
                        (Some(at), 0) => {
                            reactions.remove(at);
                        }
                        (None, 0) => {}
                        (Some(at), count) => {
                            reactions[at].count = count;
                            if changed.user_id == me {
                                reactions[at].me = changed.added;
                            }
                        }
                        (None, count) => reactions.push(v2::Reaction {
                            emoji: changed.emoji.clone(),
                            count,
                            me: changed.user_id == me && changed.added,
                        }),
                    }
                }
            }
            event::Body::TypingStarted(typing) => {
                self.known(typing.channel_id, "the channel someone types in");
                assert_ne!(typing.user_id, 0);
            }
            event::Body::Removed(_) => {}
            event::Body::ReportsChanged(changed) => {
                assert_ne!(changed.open, self.open_reports, "the number changed");
                self.open_reports = changed.open;
            }
            event::Body::PluginChanged(changed) => {
                let plugin = changed.plugin.clone().expect("a plugin");
                self.takes_plugin(&plugin);
                let before = self.plugins.insert(plugin.id.clone(), plugin.clone());
                assert_ne!(before, Some(plugin), "something about it changed");
            }
            event::Body::PluginRemoved(removed) => {
                let before = self.plugins.remove(&removed.plugin_id);
                assert!(before.is_some(), "it was running");
            }
            event::Body::ActivityStarted(started) => {
                let activity = started.activity.clone().expect("an activity");
                self.takes_activity(&activity);
                assert_ne!(started.party_time_ms, 0, "there is a time of the party");
                let before = self.activities.insert(activity.id, activity);
                assert_eq!(before, None, "an activity starts once");
            }
            event::Body::ActivityUpdated(updated) => {
                let known = self.activities.get_mut(&updated.activity_id);
                let activity = known.expect("a line of a known activity");
                assert_ne!(activity.status, updated.status, "it is another line");
                activity.status.clone_from(&updated.status);
                assert_eq!(check_activity(activity), Ok(()), "its new line");
            }
            event::Body::ActivityEnded(ended) => {
                let before = self.activities.remove(&ended.activity_id);
                assert!(before.is_some(), "the end of a known activity");
            }
        }
    }

    fn message_mut(&mut self, channel: u64, message: u64) -> Option<&mut v2::Message> {
        self.messages.get_mut(&channel)?.get_mut(&message)
    }

    /// The kinds of the events received since `from`, by name.
    pub fn kinds_since(&self, from: usize) -> Vec<&'static str> {
        self.events[from..].iter().map(event_name).collect()
    }
}

/// The name of an event's kind.
fn event_name(event: &v2::Event) -> &'static str {
    match event.body.as_ref().expect("an event has a body") {
        event::Body::MemberJoined(_) => "MemberJoined",
        event::Body::MemberUpdated(_) => "MemberUpdated",
        event::Body::MemberLeft(_) => "MemberLeft",
        event::Body::PresenceUpdated(_) => "PresenceUpdated",
        event::Body::PermissionsUpdated(_) => "PermissionsUpdated",
        event::Body::VoiceStateUpdated(_) => "VoiceStateUpdated",
        event::Body::TrackPublished(_) => "TrackPublished",
        event::Body::TrackUpdated(_) => "TrackUpdated",
        event::Body::TrackUnpublished(_) => "TrackUnpublished",
        event::Body::SubscriberChanged(_) => "SubscriberChanged",
        event::Body::FramesRefused(_) => "FramesRefused",
        event::Body::TrackPreviewChanged(_) => "TrackPreviewChanged",
        event::Body::ChannelCreated(_) => "ChannelCreated",
        event::Body::ChannelUpdated(_) => "ChannelUpdated",
        event::Body::ChannelDeleted(_) => "ChannelDeleted",
        event::Body::RoleCreated(_) => "RoleCreated",
        event::Body::RoleUpdated(_) => "RoleUpdated",
        event::Body::RoleDeleted(_) => "RoleDeleted",
        event::Body::ServerUpdated(_) => "ServerUpdated",
        event::Body::JoinCodeChanged(_) => "JoinCodeChanged",
        event::Body::MessageCreated(_) => "MessageCreated",
        event::Body::MessageUpdated(_) => "MessageUpdated",
        event::Body::MessageDeleted(_) => "MessageDeleted",
        event::Body::ReactionChanged(_) => "ReactionChanged",
        event::Body::TypingStarted(_) => "TypingStarted",
        event::Body::Removed(_) => "Removed",
        event::Body::ReportsChanged(_) => "ReportsChanged",
        event::Body::PluginChanged(_) => "PluginChanged",
        event::Body::PluginRemoved(_) => "PluginRemoved",
        event::Body::ActivityStarted(_) => "ActivityStarted",
        event::Body::ActivityUpdated(_) => "ActivityUpdated",
        event::Body::ActivityEnded(_) => "ActivityEnded",
    }
}
