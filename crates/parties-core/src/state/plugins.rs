//! What the mirror holds about plugins
//! (`docs/architecture/21-plugins.md` section 6): which of them run, with the
//! commands they take, and the activities in the channels the member sees.
//!
//! A server can say anything. A plugin or an activity that breaks a rule of
//! the protocol is not there, and a line of one that does is none; of more
//! than there may be the connection ends, as with every other collection.

use std::collections::BTreeMap;
use std::sync::Arc;

use parties_proto::limits::{MAX_ACTIVITIES, MAX_PLUGINS};
use parties_proto::plugins::{check_activity, check_plugin, check_status};
use parties_proto::v2::{self, Activity, ActivityStatus, Plugin};

use super::SessionState;
use super::change::{Change, Row};
use super::party_clock::PartyClock;
use super::table::{Table, TableFull};
use crate::page::{PageId, PageView};
use crate::parts::PluginFace;

/// What a session knows of the plugins of its server.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Plugins {
    /// The server has plugins and speaks of them: `StartActivity`,
    /// `EndActivity` and `RunCommand` are requests it knows. `false` for a
    /// server from before them and for one whose host turned them off.
    pub offered: bool,
    /// The plugins that run, by id.
    pub running: Arc<BTreeMap<String, Arc<Plugin>>>,
    /// The faces of the plugins, by id, as far as the client has them: that of
    /// one that just started comes a little later ([`Change::Plugins`] says when),
    /// or with the plugin if the session had it before.
    /// The face of one that stopped stays while it has an activity.
    pub faces: Arc<BTreeMap<String, Arc<PluginFace>>>,
    /// The activities in the channels the member may view, by id. One stays
    /// while its plugin starts anew.
    pub activities: Table<u64, Activity>,
    /// The pages the session has open. One that is over is not among them any
    /// more ([`Change::PageOver`] says why it left).
    pub pages: Table<PageId, PageView>,
    /// The clock of the server, the same one in every copy of the state.
    pub time: PartyClock,
}

impl SessionState {
    /// Takes in whether the server of this connection has plugins. One that
    /// has none and speaks of some is not believed.
    pub(super) fn plugins_are(&mut self, offered: bool) {
        if !offered {
            let had = core::mem::take(&mut self.plugins);
            // Both are the session's own and no word of the server.
            self.plugins.pages = had.pages;
            self.plugins.time = had.time;
        }
        self.plugins.offered = offered;
    }

    /// Takes in the plugins of a new snapshot.
    pub(super) fn plugins_of(&mut self, plugins: Vec<Plugin>, activities: Vec<Activity>) {
        let running = plugins.into_iter().filter(|one| check_plugin(one).is_ok());
        let running = running.take(MAX_PLUGINS);
        let running = running.map(|plugin| (plugin.id.clone(), Arc::new(plugin)));
        self.plugins.running = Arc::new(running.collect());
        let activities = activities.into_iter().filter_map(kept).take(MAX_ACTIVITIES);
        let activities = activities.map(|activity| (activity.id, activity));
        self.plugins.activities = activities.collect();
    }

    pub(super) fn plugin_changed(
        &mut self,
        changed: v2::PluginChanged,
        changes: &mut Vec<Change>,
    ) -> Result<(), TableFull> {
        let Some(plugin) = changed.plugin.filter(|_| self.plugins.offered) else {
            return Ok(());
        };
        if check_plugin(&plugin).is_err() {
            // What it was is not true any more either.
            self.plugin_removed(&plugin.id, changes);
            return Ok(());
        }
        let running = &self.plugins.running;
        if running.get(&plugin.id).is_some_and(|had| **had == plugin) {
            return Ok(());
        }
        if running.len() >= MAX_PLUGINS && !running.contains_key(&plugin.id) {
            return Err(TableFull);
        }
        Arc::make_mut(&mut self.plugins.running).insert(plugin.id.clone(), Arc::new(plugin));
        changes.push(Change::Plugins);
        Ok(())
    }

    pub(super) fn plugin_removed(&mut self, plugin: &str, changes: &mut Vec<Change>) {
        if self.plugins.running.contains_key(plugin) {
            Arc::make_mut(&mut self.plugins.running).remove(plugin);
            changes.push(Change::Plugins);
        }
    }

    /// No plugin works in this channel any more, for all the member knows. Who
    /// comes to see it again is told only of those that work there by then.
    pub(super) fn plugins_leave(&mut self, channel_id: u64, changes: &mut Vec<Change>) {
        let works = |plugin: &Plugin| plugin.channel_ids.contains(&channel_id);
        if !self.plugins.running.values().any(|plugin| works(plugin)) {
            return;
        }
        let running = Arc::make_mut(&mut self.plugins.running).values_mut();
        for plugin in running.filter(|plugin| works(plugin)) {
            let plugin = Arc::make_mut(plugin);
            plugin.channel_ids.retain(|channel| *channel != channel_id);
        }
        changes.push(Change::Plugins);
    }

    pub(super) fn activity_started(
        &mut self,
        started: v2::ActivityStarted,
        changes: &mut Vec<Change>,
    ) -> Result<(), TableFull> {
        let activity = started.activity.filter(|_| self.plugins.offered);
        activity
            .and_then(kept)
            .map_or(Ok(()), |activity| self.put_activity(activity, changes))
    }

    pub(super) fn activity_updated(
        &mut self,
        updated: v2::ActivityUpdated,
        changes: &mut Vec<Change>,
    ) -> Result<(), TableFull> {
        let Some(current) = self.plugins.activities.get(updated.activity_id) else {
            return Ok(());
        };
        let mut activity = Activity::clone(current);
        activity.status = updated.status.filter(is_whole);
        self.put_activity(activity, changes)
    }

    fn put_activity(
        &mut self,
        activity: Activity,
        changes: &mut Vec<Change>,
    ) -> Result<(), TableFull> {
        let (id, activities) = (activity.id, &mut self.plugins.activities);
        if activities.len() >= MAX_ACTIVITIES && !activities.contains(id) {
            return Err(TableFull);
        }
        if let Some(row) = activities.upsert(id, activity)? {
            changes.push(Change::Activity(Row::Upserted(id, row)));
        }
        Ok(())
    }

    pub(super) fn activity_ended(&mut self, ended: v2::ActivityEnded, changes: &mut Vec<Change>) {
        let activity = self.plugins.activities.get(ended.activity_id);
        if let Some(activity) = activity.filter(|_| ended.ended_by != 0) {
            changes.push(Change::ActivityEnded {
                activity: Arc::clone(activity),
                by: ended.ended_by,
            });
        }
        self.drop_activities(&[ended.activity_id], changes);
    }

    pub(super) fn drop_activities(&mut self, activities: &[u64], changes: &mut Vec<Change>) {
        for &id in activities {
            if self.plugins.activities.remove(id) {
                changes.push(Change::Activity(Row::Removed(id)));
            }
        }
    }
}

/// An activity as the mirror holds it. `None` for one that is no activity.
fn kept(mut activity: Activity) -> Option<Activity> {
    activity.status = activity.status.filter(is_whole);
    check_activity(&activity).is_ok().then_some(activity)
}

fn is_whole(status: &ActivityStatus) -> bool {
    check_status(status).is_ok()
}

#[cfg(test)]
mod tests;
