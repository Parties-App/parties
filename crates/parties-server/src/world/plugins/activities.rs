//! The activities of the plugins (`docs/architecture/21-plugins.md` sections
//! 4.1 and 8): who starts one, who ends it, and when it ends by itself.
//!
//! An activity belongs to its plugin and its channel. Whether it may go on is
//! one rule, [`World::is_over`], which is asked at the end of every call that
//! changed anything it depends on, and when nobody was there for long enough.
//! What a member starts is there for the plugin before it is there for
//! anybody else.

use std::collections::BTreeMap;

use parties_perm::{ChannelId, Permissions, Timestamp, UserId, require};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world as host;
use parties_plugin_host::world::StartError;
use parties_proto::limits::{MAX_ACTIVITIES, MAX_ACTIVITIES_STARTED};
use parties_proto::plugins;
use parties_proto::v2::{self, response::Payload};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use super::super::routes::plays_aux_audio;
use super::AskingPlugin;
use crate::bounds::{ACTIVITY_ALONE_MS, ACTIVITY_END_AGAIN_MS};
use crate::ids::ActivityId;
use crate::model::ChannelKind;
use crate::plugins::{Ear, KeptActivity, News, RunState};

/// What the world knows of the activities beside the database.
#[derive(Debug, Default)]
pub(super) struct Activities {
    shown: BTreeMap<ActivityId, Shown>,
    /// The database refused to forget some that are over: when it is asked
    /// again.
    again_at: Option<Timestamp>,
}

/// One activity, as long as this run of the server lasts.
#[derive(Debug)]
struct Shown {
    /// The line everybody sees.
    status: Option<v2::ActivityStatus>,
    /// How many pages of it are open.
    pages: usize,
    /// Since when nobody is in its voice channel and none of those is there.
    alone_since: Option<Timestamp>,
}

impl Shown {
    fn ends_at(&self) -> Option<Timestamp> {
        let since = self.alone_since?;
        Some(Timestamp(since.0.saturating_add(ACTIVITY_ALONE_MS)))
    }
}

/// Why an activity does not begin: for the member who asks, and for the plugin
/// that asks for one.
struct NotStarted(Reject, StartError);

/// The rights that end an activity somebody else started.
pub(super) fn manages_activity(held: Permissions, plays_sound: bool) -> bool {
    let mutes = plays_sound && held.contains(Permissions::MUTE_MEMBERS);
    mutes || held.contains(Permissions::MANAGE_CHANNELS)
}

/// What taking part in anything of a plugin needs in a channel of this kind.
pub(super) fn takes_part(kind: ChannelKind) -> Permissions {
    let needed = Permissions::VIEW_CHANNEL | Permissions::USE_ACTIVITIES;
    match kind {
        ChannelKind::Voice => needed | Permissions::CONNECT,
        ChannelKind::Text | ChannelKind::Category => needed,
    }
}

impl World {
    /// Whether a plugin may play sound.
    pub(super) fn plays_sound(&self, plugin: &PluginId) -> bool {
        let facts = self.package_state(plugin).facts();
        facts.is_some_and(|facts| facts.plays_sound())
    }

    /// The plugin works in this channel at the moment: how it is told.
    pub(super) fn works_in(&self, plugin: &PluginId, channel: ChannelId) -> Option<Ear> {
        let installed = self.d.plugins.get(plugin)?;
        let ear = self.ear_of(plugin)?;
        installed.channels.contains(&channel).then_some(ear)
    }

    // ------------------------------------------------------------------
    // The start
    // ------------------------------------------------------------------

    /// `StartActivity`.
    pub(in crate::world) fn start_activity(
        &mut self,
        auth: &Authorized,
        request: &v2::StartActivity,
    ) -> Result<Reply, Reject> {
        plugins::check_id(&request.plugin_id)?;
        let plugin = PluginId::parse(&request.plugin_id).ok_or_else(Reject::not_found)?;
        let channel = ChannelId(request.channel_id);
        let started = self.begin_activity(&plugin, channel, auth.user());
        let activity = started.map_err(|NotStarted(reject, _)| reject)?;
        Ok(Reply::from(Payload::StartActivity(
            v2::StartActivityResult {
                activity_id: activity.0,
            },
        )))
    }

    fn begin_activity(
        &mut self,
        plugin: &PluginId,
        channel: ChannelId,
        by: UserId,
    ) -> Result<ActivityId, NotStarted> {
        let ear = self.may_begin(plugin, channel, by)?;
        let number = self.d.plugins.get(plugin).map(|plugin| plugin.number);
        let number = number.ok_or_else(|| nowhere(Reject::not_found()))?;
        let id = ActivityId(self.next_id());
        let activity = KeptActivity {
            id,
            plugin: plugin.clone(),
            channel,
            started_by: by,
        };
        // The plugin first: one that is behind with too much gets no more, and
        // then nothing has happened.
        let told = ear.hear(News::Started(for_plugin(&activity, false)));
        told.map_err(|_| too_many("the plugin has too much to do"))?;
        if let Err(reject) = self.persist(|tx| tx.insert_activity(number, &activity)) {
            let _ = ear.hear(News::Ended(id.0));
            return Err(NotStarted(reject, StartError::TooMany));
        }
        self.d.activities.insert(id, activity);
        self.show(id, channel);
        self.emit_activity_started(id);
        Ok(id)
    }

    /// Whether this plugin may begin something here for this member, and how it
    /// is told then.
    fn may_begin(
        &self,
        plugin: &PluginId,
        channel: ChannelId,
        by: UserId,
    ) -> Result<Ear, NotStarted> {
        let not_there = || nowhere(Reject::not_found());
        let ear = self.works_in(plugin, channel).ok_or_else(not_there)?;
        let place = self.d.channels.get(&channel).ok_or_else(not_there)?;
        let facts = self.package_state(plugin).facts().ok_or_else(not_there)?;
        let most = facts.activities_in(place.kind);
        if most == 0 {
            let message = "the plugin has no activity for a channel of this kind";
            return Err(nowhere(Reject::invalid(message)));
        }
        let plays = facts.plays_sound() && place.kind == ChannelKind::Voice;
        self.may_start(channel, by, plays)
            .map_err(|reject| NotStarted(reject, StartError::NotAllowed))?;

        let activities = self.d.activities.values();
        let here = activities.filter(|one| one.plugin == *plugin && one.channel == channel);
        if here.count() >= most {
            let message = "one is running in the channel already";
            return Err(NotStarted(Reject::conflict(message), StartError::Running));
        }
        if self.d.activities.len() >= MAX_ACTIVITIES {
            return Err(too_many("the server has as many activities as it may"));
        }
        // Only those they see and could end: the others are not spoken of.
        let activities = self.d.activities.values();
        let theirs = activities.filter(|one| one.started_by == by && self.sees(by, one.channel));
        if theirs.count() >= MAX_ACTIVITIES_STARTED {
            return Err(too_many("you have started as many activities as you may"));
        }
        Ok(ear)
    }

    /// Whether a member may start something in a channel, and may bring sound
    /// into it when that `plays`.
    fn may_start(&self, channel: ChannelId, by: UserId, plays: bool) -> Result<(), Reject> {
        let place = self
            .d
            .channels
            .get(&channel)
            .ok_or_else(Reject::not_found)?;
        let member = self.d.members.get(&by).ok_or_else(Reject::not_found)?;
        let perm = self.perm(by).ok_or_else(Reject::not_found)?;
        let held = perm.in_channel(place, self.now);
        require(held, takes_part(place.kind))?;
        if !plays {
            return Ok(());
        }
        require(held, Permissions::USE_AUX_AUDIO)?;
        if self.devices_in(channel, by) == 0 {
            return Err(Reject::precondition("you are not in the voice channel"));
        }
        if !plays_aux_audio(held, member) {
            return Err(Reject::not_allowed("a moderator has muted you"));
        }
        Ok(())
    }

    /// The desk of the plugins is there: the activities of before go on, and
    /// whoever they wait for has the whole time to come back.
    pub(super) fn show_activities(&mut self) {
        let activities = self.d.activities.values();
        let activities: Vec<_> = activities.map(|one| (one.id, one.channel)).collect();
        for (id, channel) in activities {
            self.show(id, channel);
        }
    }

    fn show(&mut self, id: ActivityId, channel: ChannelId) {
        let is_alone = !self.rooms.contains_key(&channel);
        let shown = Shown {
            status: None,
            pages: 0,
            alone_since: is_alone.then_some(self.now),
        };
        if let Some(desk) = &mut self.plugins {
            desk.activities.shown.insert(id, shown);
        }
        self.deadline = None;
    }

    /// A run of a plugin has begun: it is told of what was there before it.
    pub(super) fn resume_activities(&self, plugin: &PluginId) {
        let Some(ear) = self.ear_of(plugin) else {
            return;
        };
        let activities = self.d.activities.values();
        for activity in activities.filter(|activity| activity.plugin == *plugin) {
            // There is room for all there can be, unless the run has ended:
            // then the next one is told.
            let _ = ear.hear(News::Started(for_plugin(activity, true)));
        }
    }

    // ------------------------------------------------------------------
    // The end
    // ------------------------------------------------------------------

    /// `EndActivity`.
    pub(in crate::world) fn end_activity(
        &mut self,
        auth: &Authorized,
        request: v2::EndActivity,
    ) -> Result<Reply, Reject> {
        let id = ActivityId(request.activity_id);
        let activity = self.d.activities.get(&id).ok_or_else(Reject::not_found)?;
        let is_own = activity.started_by == auth.user();
        if !is_own && !manages_activity(auth.held(), self.plays_sound(&activity.plugin)) {
            require(auth.held(), Permissions::MANAGE_CHANNELS)?;
        }
        self.end_activities(&[id])?;
        Ok(Reply::Empty)
    }

    fn end_activities(&mut self, over: &[ActivityId]) -> Result<(), Reject> {
        self.persist(|tx| tx.delete_activities(over))?;
        self.activities_gone(over);
        Ok(())
    }

    /// The database has none of these any more: whoever knows them is told.
    pub(super) fn activities_gone(&mut self, over: &[ActivityId]) {
        for id in over {
            let Some(activity) = self.d.activities.remove(id) else {
                continue;
            };
            if let Some(desk) = &mut self.plugins {
                desk.activities.shown.remove(id);
            }
            if let Some(ear) = self.ear_of(&activity.plugin) {
                let _ = ear.hear(News::Ended(id.0));
            }
            // Behind the end: the pages closed with it.
            self.pages_over(*id);
            self.emit_activity_ended(&activity);
        }
    }

    /// The activities of a plugin, or those in a channel.
    pub(super) fn activities_where(
        &self,
        is_one: impl Fn(&KeptActivity) -> bool,
    ) -> Vec<ActivityId> {
        let activities = self.d.activities.values().filter(|one| is_one(one));
        activities.map(|activity| activity.id).collect()
    }

    /// Ends what may not go on. When the database refuses that, everything
    /// stays as it is, and it is tried again a minute later or when something
    /// else about the plugins changes.
    pub(super) fn settle_activities(&mut self) {
        let over = self.activities_where(|activity| self.is_over(activity));
        if over.is_empty() {
            return;
        }
        let refused = self.end_activities(&over).is_err();
        if let Some(desk) = &mut self.plugins {
            let again = Timestamp(self.now.0.saturating_add(ACTIVITY_END_AGAIN_MS));
            desk.activities.again_at = refused.then_some(again);
        }
        self.deadline = None;
    }

    /// Whether an activity may not go on. It outlasts a fault after which its
    /// plugin comes back by itself, an update and a stop of the server; not a
    /// plugin that waits for somebody to do something about it.
    fn is_over(&self, activity: &KeptActivity) -> bool {
        let Some(plugin) = self.d.plugins.get(&activity.plugin) else {
            return true;
        };
        let channel = self.d.channels.get(&activity.channel);
        let channel = channel.filter(|channel| plugin.channels.contains(&channel.id));
        let package = self.package_state(&plugin.id);
        let (Some(channel), Some(facts)) = (channel, package.facts()) else {
            return true;
        };
        let has_failed = matches!(
            self.run_state(&plugin.id),
            Some(RunState::Failed { retry_at: None, .. })
        );
        let ends_at = self.shown(activity.id).and_then(Shown::ends_at);
        !plugin.is_wanted(package)
            || has_failed
            || facts.activities_in(channel.kind) == 0
            || ends_at.is_some_and(|at| at <= self.now)
    }

    fn shown(&self, activity: ActivityId) -> Option<&Shown> {
        self.plugins.as_ref()?.activities.shown.get(&activity)
    }

    // ------------------------------------------------------------------
    // Nobody is there
    // ------------------------------------------------------------------

    /// Somebody came into a voice channel or left it.
    pub(super) fn room_changed(&mut self, room: ChannelId) {
        for id in self.activities_where(|activity| activity.channel == room) {
            self.pages_changed(id, |pages| pages);
        }
    }

    /// So many pages of an activity are open from now on. Somebody is there
    /// for it as long as there is one, or people are in its voice channel.
    pub(super) fn pages_changed(&mut self, id: ActivityId, pages: impl FnOnce(usize) -> usize) {
        let Some(activity) = self.d.activities.get(&id) else {
            return;
        };
        let is_empty = !self.rooms.contains_key(&activity.channel);
        let desk = self.plugins.as_mut();
        if let Some(shown) = desk.and_then(|desk| desk.activities.shown.get_mut(&id)) {
            shown.pages = pages(shown.pages);
            let since = shown.alone_since.unwrap_or(self.now);
            shown.alone_since = (is_empty && shown.pages == 0).then_some(since);
            self.deadline = None;
        }
    }

    /// When an activity ends next because nobody is there.
    pub(in crate::world) fn next_activity_end(&self) -> Option<Timestamp> {
        let activities = &self.plugins.as_ref()?.activities;
        let ends = activities.shown.values().filter_map(Shown::ends_at);
        // One that is over already waits for the database.
        ends.filter(|at| *at > self.advanced_to)
            .chain(activities.again_at)
            .min()
    }

    /// The end of the call sees to the activities whose time is up.
    pub(in crate::world) fn expire_activities(&mut self) {
        let due = self.next_activity_end().is_some_and(|at| at <= self.now);
        if let Some(desk) = self.plugins.as_mut().filter(|_| due) {
            desk.activities.again_at = None;
            desk.runs.look_again();
        }
    }

    /// The line everybody sees for an activity, if its plugin gave one.
    pub(in crate::world) fn activity_status(
        &self,
        activity: ActivityId,
    ) -> Option<v2::ActivityStatus> {
        self.shown(activity)?.status.clone()
    }
}

impl AskingPlugin<'_> {
    /// Starts an activity for a member, whose rights count and not those of the
    /// plugin.
    ///
    /// # Errors
    ///
    /// Why there is none.
    pub fn start_activity(&mut self, channel: u64, by: u64) -> Result<u64, StartError> {
        let plugin = self.plugin.id.clone();
        let started = self
            .world
            .begin_activity(&plugin, ChannelId(channel), UserId(by));
        started.map(|id| id.0).map_err(|NotStarted(_, error)| error)
    }

    /// The line of an activity of this plugin is another one.
    pub fn set_status(&mut self, activity: u64, status: Option<v2::ActivityStatus>) {
        let Some(activity) = self.own_activity(activity) else {
            return;
        };
        let desk = self.world.plugins.as_mut();
        let shown = desk.and_then(|desk| desk.activities.shown.get_mut(&activity));
        let is_new = shown.is_some_and(|shown| {
            let is_new = shown.status != status;
            shown.status = status;
            is_new
        });
        if is_new {
            self.world.emit_activity_updated(activity);
        }
    }

    /// Ends an activity of this plugin. When the database refuses that it goes
    /// on, and why is in the outcome.
    pub fn end_activity(&mut self, activity: u64) {
        if let Some(activity) = self.own_activity(activity) {
            let _ = self.world.end_activities(&[activity]);
        }
    }

    fn own_activity(&self, activity: u64) -> Option<ActivityId> {
        let activity = self.world.d.activities.get(&ActivityId(activity))?;
        (activity.plugin == self.plugin.id).then_some(activity.id)
    }
}

/// An activity for its plugin.
fn for_plugin(activity: &KeptActivity, resumed: bool) -> host::Activity {
    host::Activity {
        id: activity.id.0,
        channel: activity.channel.0,
        started_by: activity.started_by.0,
        resumed,
    }
}

fn nowhere(reject: Reject) -> NotStarted {
    NotStarted(reject, StartError::NoSuchChannel)
}

fn too_many(message: &str) -> NotStarted {
    NotStarted(Reject::limit(message), StartError::TooMany)
}
