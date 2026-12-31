//! The tables `plugins`, what belongs to each, `plugin_authors` and `removed_plugins`
//! (`docs/architecture/21-plugins.md` section 8).

use std::collections::{BTreeMap, BTreeSet};

use parties_perm::{ChannelId, UserId};
use parties_plugin_api::manifest::PluginId;
use rusqlite::{OptionalExtension as _, params};

use super::{Storage, StorageError, Tx, corrupt, loaded, stored};
use crate::ids::PluginNumber;
use crate::plugins::{InstalledPlugin, OffBecause, PluginAuthor, Secret, SettingValue};

/// A value to write for a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StoredValue {
    Plain(String),
    Secret(Secret),
}

pub(super) fn plugin_id(table: &'static str, text: &str) -> Result<PluginId, StorageError> {
    PluginId::parse(text).ok_or_else(|| corrupt(table, "plugin_id is no id of a plugin"))
}

impl Storage {
    pub(super) fn load_plugins(&self) -> Result<BTreeMap<PluginId, InstalledPlugin>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, plugin_id, version, sha512, enabled, off_because, was_approved FROM plugins")?;
        let mut rows = statement.query([])?;
        let mut plugins = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let number = PluginNumber(loaded(row.get(0)?));
            let id = plugin_id("plugins", &row.get::<_, String>(1)?)?;
            let hash: Vec<u8> = row.get(3)?;
            let off_because: Option<i64> = row.get(5)?;
            let off_because = off_because.map(|stored| {
                OffBecause::load(stored)
                    .ok_or_else(|| corrupt("plugins", "off_because is no reason"))
            });
            let plugin = InstalledPlugin {
                number,
                id: id.clone(),
                version: row.get(2)?,
                sha512: hash
                    .try_into()
                    .map_err(|_| corrupt("plugins", "sha512 does not have 64 bytes"))?,
                enabled: row.get(4)?,
                off_because: off_because.transpose()?,
                approved: self.approved(number)?,
                was_approved: row.get(6)?,
                channels: self.plugin_channels(number)?,
                settings: self.plugin_settings(number)?,
            };
            plugins.insert(id, plugin);
        }
        Ok(plugins)
    }

    fn approved(&self, plugin: PluginNumber) -> Result<BTreeSet<String>, StorageError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT capability FROM plugin_capabilities WHERE plugin = ?1")?;
        let rows = statement.query_map([stored(plugin.0)], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn plugin_channels(&self, plugin: PluginNumber) -> Result<BTreeSet<ChannelId>, StorageError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT channel_id FROM plugin_channels WHERE plugin = ?1")?;
        let channel = |row: &rusqlite::Row<'_>| Ok(ChannelId(loaded(row.get(0)?)));
        let rows = statement.query_map([stored(plugin.0)], channel)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The settings with what is not secret of them.
    fn plugin_settings(
        &self,
        plugin: PluginNumber,
    ) -> Result<BTreeMap<String, SettingValue>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT key, CASE secret WHEN 0 THEN value END FROM plugin_settings WHERE plugin = ?1",
        )?;
        let rows = statement.query_map([stored(plugin.0)], |row| {
            let value: Option<String> = row.get(1)?;
            let value = value.map_or(SettingValue::Secret, SettingValue::Plain);
            Ok((row.get(0)?, value))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What a secret of a plugin says; `None` when nobody gave it.
    pub(crate) fn plugin_secret(
        &self,
        plugin: PluginNumber,
        key: &str,
    ) -> Result<Option<Secret>, StorageError> {
        let secret = self.connection.query_row(
            "SELECT value FROM plugin_settings WHERE plugin = ?1 AND key = ?2 AND secret = 1",
            params![stored(plugin.0), key],
            |row| row.get(0).map(Secret::new),
        );
        Ok(secret.optional()?)
    }

    /// The plugins that were removed and whose files are still there, each
    /// with whether its folder stays.
    pub(super) fn load_removed_plugins(&self) -> Result<BTreeMap<PluginId, bool>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT plugin_id, keep_files FROM removed_plugins")?;
        let mut rows = statement.query([])?;
        let mut removed = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let id = plugin_id("removed_plugins", &row.get::<_, String>(0)?)?;
            removed.insert(id, row.get(1)?);
        }
        Ok(removed)
    }

    /// The names plugins wrote messages under, by the number they have as the
    /// author.
    pub(super) fn load_plugin_authors(
        &self,
    ) -> Result<BTreeMap<UserId, PluginAuthor>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, plugin_id, name FROM plugin_authors")?;
        let mut rows = statement.query([])?;
        let mut authors = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let author = PluginAuthor {
                plugin: plugin_id("plugin_authors", &row.get::<_, String>(1)?)?,
                name: row.get(2)?,
            };
            authors.insert(UserId(loaded(row.get(0)?)), author);
        }
        Ok(authors)
    }
}

impl Tx<'_> {
    /// Writes a plugin but for its settings.
    pub(crate) fn put_plugin(&self, plugin: &InstalledPlugin) -> Result<(), StorageError> {
        let number = stored(plugin.number.0);
        self.tx.execute(
            "INSERT INTO plugins \
             (id, plugin_id, version, sha512, enabled, off_because, was_approved) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT (id) DO UPDATE SET \
             version = excluded.version, sha512 = excluded.sha512, enabled = excluded.enabled, \
             off_because = excluded.off_because, was_approved = excluded.was_approved",
            params![
                number,
                plugin.id.as_str(),
                plugin.version,
                plugin.sha512.as_slice(),
                plugin.enabled,
                plugin.off_because.map(OffBecause::stored),
                plugin.was_approved,
            ],
        )?;
        self.tx.execute(
            "DELETE FROM plugin_capabilities WHERE plugin = ?1",
            [number],
        )?;
        for capability in &plugin.approved {
            self.tx.execute(
                "INSERT INTO plugin_capabilities (plugin, capability) VALUES (?1, ?2)",
                params![number, capability],
            )?;
        }
        self.tx
            .execute("DELETE FROM plugin_channels WHERE plugin = ?1", [number])?;
        for channel in &plugin.channels {
            self.tx.execute(
                "INSERT INTO plugin_channels (plugin, channel_id) VALUES (?1, ?2)",
                params![number, stored(channel.0)],
            )?;
        }
        Ok(())
    }

    /// Writes the value of a setting; `None` takes it away.
    pub(crate) fn put_plugin_setting(
        &self,
        plugin: PluginNumber,
        key: &str,
        value: Option<&StoredValue>,
    ) -> Result<(), StorageError> {
        let number = stored(plugin.0);
        let (value, secret) = match value {
            Some(StoredValue::Plain(value)) => (value.as_str(), false),
            Some(StoredValue::Secret(secret)) => (secret.says(), true),
            None => {
                self.tx.execute(
                    "DELETE FROM plugin_settings WHERE plugin = ?1 AND key = ?2",
                    params![number, key],
                )?;
                return Ok(());
            }
        };
        self.tx.execute(
            "INSERT OR REPLACE INTO plugin_settings (plugin, key, value, secret) \
             VALUES (?1, ?2, ?3, ?4)",
            params![number, key, value, secret],
        )?;
        Ok(())
    }

    /// Removes a plugin with its settings, secrets and channels, and records
    /// that its files are still there.
    pub(crate) fn remove_plugin(
        &self,
        plugin: &InstalledPlugin,
        keep_files: bool,
    ) -> Result<(), StorageError> {
        self.tx.execute(
            "DELETE FROM plugins WHERE id = ?1",
            [stored(plugin.number.0)],
        )?;
        self.tx.execute(
            "INSERT INTO removed_plugins (plugin_id, keep_files) VALUES (?1, ?2)",
            params![plugin.id.as_str(), keep_files],
        )?;
        Ok(())
    }

    /// Records under which name a plugin writes.
    pub(crate) fn insert_plugin_author(
        &self,
        id: UserId,
        author: &PluginAuthor,
    ) -> Result<(), StorageError> {
        self.tx.execute(
            "INSERT INTO plugin_authors (id, plugin_id, name) VALUES (?1, ?2, ?3)",
            params![stored(id.0), author.plugin.as_str(), author.name],
        )?;
        Ok(())
    }

    /// Records that the files of a removed plugin are gone.
    pub(crate) fn plugin_files_gone(&self, plugin: &PluginId) -> Result<(), StorageError> {
        self.tx.execute(
            "DELETE FROM removed_plugins WHERE plugin_id = ?1",
            [plugin.as_str()],
        )?;
        Ok(())
    }
}
