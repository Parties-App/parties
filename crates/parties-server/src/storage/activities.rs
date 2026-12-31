//! The table `plugin_activities` (`docs/architecture/21-plugins.md` section 8).

use std::collections::BTreeMap;

use parties_perm::{ChannelId, UserId};
use rusqlite::params;

use super::plugins::plugin_id;
use super::{Storage, StorageError, Tx, loaded, stored};
use crate::ids::{ActivityId, PluginNumber};
use crate::plugins::KeptActivity;

impl Storage {
    pub(super) fn load_activities(
        &self,
    ) -> Result<BTreeMap<ActivityId, KeptActivity>, StorageError> {
        let mut statement = self.connection.prepare(
            "SELECT activity.id, plugins.plugin_id, activity.channel_id, activity.started_by \
             FROM plugin_activities AS activity JOIN plugins ON plugins.id = activity.plugin",
        )?;
        let mut rows = statement.query([])?;
        let mut activities = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let activity = KeptActivity {
                id: ActivityId(loaded(row.get(0)?)),
                plugin: plugin_id("plugins", &row.get::<_, String>(1)?)?,
                channel: ChannelId(loaded(row.get(2)?)),
                started_by: UserId(loaded(row.get(3)?)),
            };
            activities.insert(activity.id, activity);
        }
        Ok(activities)
    }
}

impl Tx<'_> {
    pub(crate) fn insert_activity(
        &self,
        plugin: PluginNumber,
        activity: &KeptActivity,
    ) -> Result<(), StorageError> {
        self.tx.execute(
            "INSERT INTO plugin_activities (id, plugin, channel_id, started_by) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                stored(activity.id.0),
                stored(plugin.0),
                stored(activity.channel.0),
                stored(activity.started_by.0),
            ],
        )?;
        Ok(())
    }

    /// Forgets activities; one that went with its plugin or its channel is no
    /// error.
    pub(crate) fn delete_activities(&self, activities: &[ActivityId]) -> Result<(), StorageError> {
        for activity in activities {
            self.tx.execute(
                "DELETE FROM plugin_activities WHERE id = ?1",
                [stored(activity.0)],
            )?;
        }
        Ok(())
    }
}
