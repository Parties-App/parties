//! The requests about plugins (`docs/architecture/21-plugins.md` sections 6
//! and 8), and how a package becomes a plugin.
//!
//! | Request | What it does |
//! |---|---|
//! | `InstallPlugin` | Gives a token for an upload stream |
//! | `ApprovePlugin` | Records that the owner agrees to what the plugin asks for |
//! | `ConfigurePlugin`, `SetPluginChannels`, `EnablePlugin` | Change what the server keeps of it |
//! | `RemovePlugin` | Forgets it; its files go afterwards |
//! | `ListPlugins` | All of them, with what each does or waits for |
//! | `FetchPluginLog` | The last a plugin wrote |
//! | `StartActivity`, `EndActivity` | What runs of a plugin in a channel (`activities`) |
//! | `RunCommand` | Handed to the plugin, and answered when it does (`commands`) |
//!
//! The world never touches a package. The network part reads and checks it
//! and asks here before and after it puts the file in its place: only then
//! is the plugin there. While a [`PluginTicket`] lives, no other package is
//! taken, so that two never meet in one folder.
//!
//! Nor does the world run a plugin. It says which are wanted and is told what
//! became of them (`runs`), tells them who comes and goes (`rooms`), answers
//! what they ask (`questions`) and writes what they say (`messages`).

mod activities;
mod commands;
mod install;
mod messages;
mod questions;
mod rooms;
mod runs;

use std::collections::{BTreeMap, BTreeSet};

use parties_perm::{ChannelId, Permissions, RoleId, Timestamp, UserId};
use parties_plugin_api::manifest::{PluginId, Setting, SettingKind};
use parties_proto::plugins::{self, PluginError};
use parties_proto::request::{Area, RequestKind};
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, response::Payload};

pub use self::install::PluginTicket;
pub use self::questions::AskingPlugin;

use self::activities::Activities;
use self::commands::OpenCommands;
use self::install::Install;
use self::runs::Runs;
use super::World;
use super::access::{Authorized, Reject, Reply};
use crate::audit::{AuditAction, AuditChanges, AuditEntry, AuditTarget};
use crate::model::ChannelKind;
use crate::outcome::Outcome;
use crate::plugins::{
    InstalledPlugin, OffBecause, PackageState, Packages, PartyClock, PluginFacts, Secret,
    SettingValue,
};
use crate::storage::{StorageError, StoredValue, Tx};

/// What the world knows of plugins beside the database.
#[derive(Debug, Default)]
pub(super) struct PluginDesk {
    /// The packages are still being read: nothing but the list is given out.
    is_reading: bool,
    /// What the packages say.
    facts: BTreeMap<PluginId, PluginFacts>,
    /// The plugins whose package could not be read. One that is neither here
    /// nor above has to be installed again.
    unreadable: BTreeSet<PluginId>,
    /// The plugins the start turned off while the database refused to keep
    /// that, each with its entry in the log.
    unwritten: BTreeMap<PluginId, AuditEntry>,
    /// The package that was announced last.
    install: Option<Install>,
    /// The plugins that run or are to.
    runs: Runs,
    /// What of the activities is not in the database.
    activities: Activities,
    /// The commands without an answer.
    commands: OpenCommands,
    /// The time of the party, where a network part keeps it.
    clock: Option<PartyClock>,
}

impl From<PluginError> for Reject {
    fn from(error: PluginError) -> Self {
        Self::invalid(&error.to_string())
    }
}

/// The field of an audit entry that names a setting. A key of a manifest
/// alone could pass for a field of ours.
fn setting_field(key: &str) -> String {
    format!("setting.{key}")
}

/// The fields of an audit entry that name the channels a plugin works in from
/// now on, and those it no longer works in.
const CHANNELS_ADDED: &str = "channels_added";
const CHANNELS_REMOVED: &str = "channels_removed";

/// Whether two lists name the same, each in any order and once.
fn same(asked: &[String], named: &[String]) -> bool {
    asked.len() == named.len() && asked.iter().all(|one| named.contains(one))
}

impl World {
    /// Whether the server takes requests of this kind at all.
    pub(super) fn offered(&self, kind: RequestKind) -> Result<(), Reject> {
        if kind.area() != Area::Plugins {
            return Ok(());
        }
        match &self.plugins {
            None => Err(Reject::unsupported("this server has no plugins")),
            Some(desk) if desk.is_reading && kind != RequestKind::ListPlugins => {
                Err(Reject::precondition(
                    "the server has just started and is reading the packages of its plugins: \
                     try again in a moment",
                ))
            }
            Some(_) => Ok(()),
        }
    }

    fn plugin_desk(&mut self) -> Result<&mut PluginDesk, Reject> {
        self.plugins.as_mut().ok_or_else(Reject::internal)
    }

    fn package_state(&self, plugin: &PluginId) -> PackageState<'_> {
        let Some(desk) = &self.plugins else {
            return PackageState::Checking;
        };
        match desk.facts.get(plugin) {
            Some(facts) => PackageState::Read(facts),
            None if desk.is_reading => PackageState::Checking,
            None if desk.unreadable.contains(plugin) => PackageState::Unreadable,
            None => PackageState::Missing,
        }
    }

    /// What the package of a plugin says, or why nobody knows.
    fn plugin_facts(&self, plugin: &InstalledPlugin) -> Result<&PluginFacts, Reject> {
        let package = self.package_state(&plugin.id);
        package.facts().ok_or_else(|| {
            let lacking = plugin.lacking(package);
            Reject::precondition(&lacking.map(|(_, reason)| reason).unwrap_or_default())
        })
    }

    /// Whether somebody stands where the owner stands.
    fn is_owner(&self, user: UserId) -> bool {
        let perm = self.perm(user);
        perm.is_some_and(|perm| perm.server().owner_id == user)
    }

    fn owner_only(&self, user: UserId, what: &str) -> Result<(), Reject> {
        if self.is_owner(user) {
            Ok(())
        } else {
            let message = format!("only the owner of the server {what}");
            Err(Reject::not_allowed(&message))
        }
    }

    /// The plugin a request names.
    fn plugin_named(&self, id: &str) -> Result<InstalledPlugin, Reject> {
        plugins::check_id(id)?;
        let plugin = PluginId::parse(id).and_then(|id| self.d.plugins.get(&id));
        plugin.cloned().ok_or_else(Reject::not_found)
    }

    /// Writes a plugin with its entry in the log, and keeps it.
    fn store_plugin(
        &mut self,
        plugin: InstalledPlugin,
        settings: &[(String, Option<StoredValue>)],
        entry: &AuditEntry,
    ) -> Result<(), Reject> {
        self.persist_plugins(|tx| {
            tx.put_plugin(&plugin)?;
            for (key, value) in settings {
                tx.put_plugin_setting(plugin.number, key, value.as_ref())?;
            }
            tx.audit(entry)
        })?;
        self.d.plugins.insert(plugin.id.clone(), plugin);
        self.plugins_changed();
        Ok(())
    }

    /// Writes something about a plugin, and with it what the start could not:
    /// either the database has all of it afterwards, or nothing.
    fn persist_plugins(
        &mut self,
        write: impl FnOnce(&Tx<'_>) -> Result<(), StorageError>,
    ) -> Result<(), Reject> {
        let unwritten = self.plugins.as_mut().map(|desk| &mut desk.unwritten);
        let unwritten = unwritten.map(core::mem::take).unwrap_or_default();
        let turned_off: Vec<_> = unwritten
            .iter()
            .filter_map(|(id, entry)| Some((self.d.plugins.get(id)?.clone(), entry)))
            .collect();
        let written = self.persist(|tx| {
            for (plugin, entry) in &turned_off {
                tx.put_plugin(plugin)?;
                tx.audit(entry)?;
            }
            write(tx)
        });
        if written.is_err()
            && let Some(desk) = &mut self.plugins
        {
            desk.unwritten = unwritten;
        }
        written
    }

    // ------------------------------------------------------------------
    // The start
    // ------------------------------------------------------------------

    /// The server has plugins and starts to read their packages: they are
    /// listed as such, and no other request about them is carried out until
    /// [`World::serve_plugins`].
    pub fn read_plugins(&mut self) {
        self.plugins = Some(PluginDesk {
            is_reading: true,
            ..PluginDesk::default()
        });
        self.show_activities();
    }

    /// The clock the plugins of this server go by is this one. Before the
    /// server has plugins there is none to keep.
    pub fn keep_party_time(&mut self, clock: PartyClock) {
        if let Some(desk) = &mut self.plugins {
            desk.clock = Some(clock);
        }
    }

    /// The time of the party, in milliseconds since the Unix epoch; 0 where
    /// there are no plugins.
    pub(super) fn party_time(&self) -> u64 {
        let desk = self.plugins.as_ref();
        desk.map_or(0, |desk| {
            desk.clock.map_or(self.now.0, |clock| clock.now_ms())
        })
    }

    /// From now on the server takes requests about plugins. `packages` is
    /// what became of the packages of all that are installed; `gone` are the
    /// removed plugins whose files are gone. A plugin without a package is
    /// turned off, and so is one that may have ended the server, which it does
    /// not get another chance to when the database refuses to keep that; one
    /// whose package only could not be read stays as it is. One that was
    /// turned off while it was prepared says why the server ended.
    pub fn serve_plugins(
        &mut self,
        packages: Packages,
        gone: &[PluginId],
        now: Timestamp,
    ) -> Outcome {
        self.begin(now);
        let Packages {
            read,
            unreadable,
            ended_preparing,
            ended_often,
        } = packages;
        let facts: BTreeMap<_, _> = read
            .into_iter()
            .map(|facts| (facts.id.clone(), facts))
            .collect();
        for plugin in gone {
            self.forget_removed(plugin);
        }
        if self.plugins.is_none() {
            self.read_plugins();
        }
        if let Some(desk) = &mut self.plugins {
            desk.is_reading = false;
            desk.facts = facts;
            desk.unreadable = unreadable;
        }
        let installed: Vec<_> = self.d.plugins.values().cloned().collect();
        for plugin in installed {
            let is_there = !matches!(self.package_state(&plugin.id), PackageState::Missing);
            let because = if ended_preparing.contains(&plugin.id) {
                Some(OffBecause::EndedPreparing)
            } else if ended_often && plugin.enabled {
                Some(OffBecause::EndedOften)
            } else {
                None
            };
            if plugin.enabled && !is_there {
                self.turn_off(plugin, None);
            } else if because.is_some() && (plugin.enabled || plugin.off_because != because) {
                self.turn_off(plugin, because);
            }
        }
        let desk = self.plugins.as_ref();
        if desk.is_some_and(|desk| !desk.unwritten.is_empty()) {
            // A failure is in the outcome.
            let _ = self.persist_plugins(|_| Ok(()));
        }
        self.plugins_changed();
        self.finish()
    }

    /// The server turns a plugin off, which has lost its package when there is
    /// no other reason. This one time a change is in memory before it is in the
    /// database, for what is to be kept from running must not depend on that:
    /// the next thing that is written about any plugin takes it along.
    fn turn_off(&mut self, mut plugin: InstalledPlugin, because: Option<OffBecause>) {
        let mut changes = AuditChanges::new();
        changes.change("enabled", &plugin.enabled, &false);
        plugin.enabled = false;
        plugin.off_because = because;
        let target = AuditTarget::Plugin(plugin.number);
        let reason = because.map_or("its package is missing or damaged", OffBecause::words);
        let entry = self.audit_entry(None, AuditAction::PluginEnabled, target, changes, reason);
        if let Some(desk) = &mut self.plugins {
            desk.unwritten.insert(plugin.id.clone(), entry);
        }
        self.d.plugins.insert(plugin.id.clone(), plugin);
    }

    /// The files of a removed plugin are gone: its id can be installed
    /// again.
    pub fn plugin_files_gone(&mut self, plugin: &PluginId, now: Timestamp) -> Outcome {
        self.begin(now);
        self.forget_removed(plugin);
        self.finish()
    }

    fn forget_removed(&mut self, plugin: &PluginId) {
        if self.persist(|tx| tx.plugin_files_gone(plugin)).is_ok() {
            self.d.removed_plugins.remove(plugin);
            self.plugins_changed();
        }
    }

    // ------------------------------------------------------------------
    // Changing
    // ------------------------------------------------------------------

    /// `ApprovePlugin`.
    pub(super) fn approve_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::ApprovePlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        self.owner_only(auth.user(), "approves what a plugin asks for")?;
        plugins::check_approve(request)?;
        let mut plugin = self.plugin_named(&request.plugin_id)?;
        let facts = self.plugin_facts(&plugin)?;
        if request.version != facts.version || !same(facts.asked(), &request.capabilities) {
            return Err(Reject::conflict(
                "the installed package is another version or asks for something else",
            ));
        }
        let unapproved = plugin.unapproved(facts);
        if unapproved.is_empty() {
            return Ok(Reply::Empty);
        }
        let mut changes = AuditChanges::new();
        changes.added("approved", unapproved);
        plugin.approved = facts.asked().iter().cloned().collect();
        let target = AuditTarget::Plugin(plugin.number);
        let entry = self.audit_by(auth, AuditAction::PluginApproved, target, changes, reason);
        self.store_plugin(plugin, &[], &entry)?;
        Ok(Reply::Empty)
    }

    /// `ConfigurePlugin`.
    pub(super) fn configure_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::ConfigurePlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        plugins::check_configure(request)?;
        let mut plugin = self.plugin_named(&request.plugin_id)?;
        let facts = self.plugin_facts(&plugin)?;
        let mut changes = AuditChanges::new();
        let mut values = Vec::new();
        for change in &request.changes {
            let setting = facts
                .setting(&change.key)
                .ok_or_else(|| Reject::invalid("the plugin has no setting with this key"))?;
            let value = self.read_value(setting, change.value.as_ref())?;
            let field = setting_field(&setting.key);
            let before = plugin.settings.get(&setting.key);
            match (before, &value) {
                (Some(SettingValue::Secret), _) | (_, Some(StoredValue::Secret(_))) => {
                    changes.secret(&field);
                }
                (Some(SettingValue::Plain(before)), Some(StoredValue::Plain(value))) => {
                    changes.change(&field, before, value);
                }
                (None, Some(StoredValue::Plain(value))) => changes.set(&field, value),
                (Some(SettingValue::Plain(before)), None) => changes.removed(&field, before),
                (None, None) => {}
            }
            match &value {
                Some(StoredValue::Plain(value)) => {
                    let value = SettingValue::Plain(value.clone());
                    plugin.settings.insert(setting.key.clone(), value);
                }
                Some(StoredValue::Secret(_)) => {
                    plugin
                        .settings
                        .insert(setting.key.clone(), SettingValue::Secret);
                }
                None => {
                    plugin.settings.remove(&setting.key);
                }
            }
            values.push((setting.key.clone(), value));
        }
        if changes.is_empty() {
            return Ok(Reply::Empty);
        }
        let target = AuditTarget::Plugin(plugin.number);
        let entry = self.audit_by(auth, AuditAction::PluginConfigured, target, changes, reason);
        let id = plugin.id.clone();
        self.store_plugin(plugin, &values, &entry)?;
        self.plugin_configured(&id);
        Ok(Reply::Empty)
    }

    /// The value a request gives a setting, as it is kept. No error says
    /// what the value was.
    fn read_value(
        &self,
        setting: &Setting,
        value: Option<&Value>,
    ) -> Result<Option<StoredValue>, Reject> {
        let is_secret = matches!(setting.kind, SettingKind::Secret { .. });
        let text = match value {
            None => return Ok(None),
            Some(Value::Text(text)) if !is_secret => text,
            Some(Value::Secret(secret)) if is_secret => &secret.value,
            Some(Value::Text(_)) => return Err(Reject::invalid("this setting is a secret")),
            Some(Value::Secret(_)) => return Err(Reject::invalid("this setting is no secret")),
        };
        let kept = setting
            .kind
            .read(text)
            .map_err(|error| Reject::invalid(&format!("{}: {error}", setting.key)))?;
        if is_secret {
            return Ok(Some(StoredValue::Secret(Secret(kept))));
        }
        let mut roles = kept.split(',').filter_map(|id| id.parse().ok()).map(RoleId);
        if setting.kind == SettingKind::Roles && !roles.all(|role| self.d.roles.contains_key(&role))
        {
            return Err(Reject::not_found());
        }
        Ok(Some(StoredValue::Plain(kept)))
    }

    /// `SetPluginChannels`.
    pub(super) fn set_plugin_channels(
        &mut self,
        auth: &Authorized,
        request: &v2::SetPluginChannels,
        reason: &str,
    ) -> Result<Reply, Reject> {
        plugins::check_channels(request)?;
        let mut plugin = self.plugin_named(&request.plugin_id)?;
        let facts = self.plugin_facts(&plugin)?;
        let overhears = facts.overhears();
        // What the member does not see stays, and nothing says that it is
        // there.
        let mut channels = plugin.channels.clone();
        channels.retain(|channel| !self.sees(auth.user(), *channel));
        for id in request.channel_ids.iter().copied().map(ChannelId) {
            if !self.sees(auth.user(), id) {
                return Err(Reject::not_found());
            }
            let kind = self.d.channels.get(&id).map(|channel| channel.kind);
            if kind == Some(ChannelKind::Category) {
                return Err(Reject::invalid(
                    "a plugin works in channels, not in a category",
                ));
            }
            channels.insert(id);
        }
        let mut changes = AuditChanges::new();
        let added = channels.difference(&plugin.channels);
        changes.added(CHANNELS_ADDED, added.map(|channel| channel.0));
        if overhears && !changes.is_empty() {
            self.owner_only(auth.user(), "lets a plugin hear or read in a channel")?;
        }
        let removed = plugin.channels.difference(&channels);
        changes.taken_out(CHANNELS_REMOVED, removed.map(|channel| channel.0));
        if changes.is_empty() {
            return Ok(Reply::Empty);
        }
        plugin.channels = channels;
        let target = AuditTarget::Plugin(plugin.number);
        let entry = self.audit_by(
            auth,
            AuditAction::PluginChannelsSet,
            target,
            changes,
            reason,
        );
        let id = plugin.id.clone();
        self.store_plugin(plugin, &[], &entry)?;
        self.plugin_configured(&id);
        Ok(Reply::Empty)
    }

    /// Whether a member sees a channel. One that is not there is not seen.
    fn sees(&self, user: UserId, channel: ChannelId) -> bool {
        let perm = self.perm(user).zip(self.d.channels.get(&channel));
        perm.is_some_and(|(perm, channel)| {
            let held = perm.in_channel(channel, self.now);
            held.contains(Permissions::VIEW_CHANNEL)
        })
    }

    /// `EnablePlugin`.
    pub(super) fn enable_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::EnablePlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        let mut plugin = self.plugin_named(&request.plugin_id)?;
        if request.enabled {
            self.plugin_facts(&plugin)?;
        }
        if plugin.enabled == request.enabled {
            return Ok(Reply::Empty);
        }
        let mut changes = AuditChanges::new();
        changes.change("enabled", &plugin.enabled, &request.enabled);
        plugin.enabled = request.enabled;
        plugin.off_because = None;
        let target = AuditTarget::Plugin(plugin.number);
        let entry = self.audit_by(auth, AuditAction::PluginEnabled, target, changes, reason);
        self.store_plugin(plugin, &[], &entry)?;
        Ok(Reply::Empty)
    }

    /// `RemovePlugin`.
    pub(super) fn remove_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::RemovePlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        self.owner_only(auth.user(), "removes plugins")?;
        let plugin = self.plugin_named(&request.plugin_id)?;
        let desk = self.plugin_desk()?;
        let install = desk
            .install
            .as_ref()
            .filter(|install| install.is_under_way());
        let found = install.and_then(|install| install.found.as_ref());
        if found.is_some_and(|found| found.id == plugin.id) {
            return Err(Reject::conflict(
                "a new package of the plugin is on its way",
            ));
        }
        let mut changes = AuditChanges::new();
        changes.removed("version", &plugin.version);
        changes.set("keep_files", request.keep_files);
        let target = AuditTarget::Plugin(plugin.number);
        let entry = self.audit_by(auth, AuditAction::PluginRemoved, target, changes, reason);
        self.persist_plugins(|tx| {
            tx.remove_plugin(&plugin, request.keep_files)?;
            tx.audit(&entry)
        })?;
        let its = self.activities_where(|activity| activity.plugin == plugin.id);
        self.activities_gone(&its);
        self.d.plugins.remove(&plugin.id);
        let desk = self.plugin_desk()?;
        desk.facts.remove(&plugin.id);
        desk.unreadable.remove(&plugin.id);
        desk.runs.forget(&plugin.id);
        self.d.removed_plugins.insert(plugin.id, request.keep_files);
        Ok(Reply::Empty)
    }

    /// `ListPlugins`.
    pub(super) fn list_plugins(&mut self, auth: &Authorized) -> Result<Payload, Reject> {
        let sees = |channel| self.sees(auth.user(), channel);
        let listed = self.d.plugins.values();
        let listed = listed.map(|plugin| {
            let package = self.package_state(&plugin.id);
            plugin.listed(package, self.run_state(&plugin.id), self.now, sees)
        });
        Ok(Payload::ListPlugins(plugins::page(listed.collect())))
    }
}
