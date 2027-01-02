//! From the announcement of a package to the plugin.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};

use parties_perm::{Timestamp, UserId};
use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::limits::{CONTENT_HASH_LEN, MAX_PLUGINS, PLUGIN_UPLOAD_WAIT, UPLOAD_TOKEN_LEN};
use parties_proto::plugins;
use parties_proto::v2::{self, PluginConflict, response::Payload};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use super::settings::setting_field;
use super::{CHANNELS_ADDED, CHANNELS_REMOVED};
use crate::audit::{AuditAction, AuditChanges, AuditTarget};
use crate::ids::PluginNumber;
use crate::model::ChannelKind;
use crate::outcome::Outcome;
use crate::plugins::{IncludedPlugin, InstalledPlugin, PluginFacts, SettingValue};
use crate::storage::StoredValue;

/// A package on its way.
#[derive(Debug)]
pub(super) struct Install {
    /// What an upload stream names it by. `None`: it comes with the server, and
    /// no stream brings it.
    token: Option<[u8; UPLOAD_TOKEN_LEN]>,
    by: UserId,
    reason: String,
    size: u64,
    sha512: [u8; CONTENT_HASH_LEN],
    /// When the token ends if no stream names it.
    until: Timestamp,
    /// Who works on it, once a stream named the token.
    ticket: Option<Weak<()>>,
    /// What it turned out to be.
    pub(super) found: Option<PluginFacts>,
}

impl Install {
    pub(super) fn is_under_way(&self) -> bool {
        let ticket = self.ticket.as_ref();
        ticket.is_some_and(|ticket| ticket.strong_count() > 0)
    }

    fn is_of(&self, ticket: &PluginTicket) -> bool {
        let own = self.ticket.as_ref();
        own.is_some_and(|own| own.ptr_eq(&Arc::downgrade(&ticket.hold)))
    }
}

/// An upload stream may bring the package that was announced, or the file of one
/// that comes with the server may be read. No other is taken until this is
/// dropped.
#[derive(Debug)]
pub struct PluginTicket {
    /// Names the package while it is on its way.
    pub number: PluginNumber,
    /// How many bytes it has.
    pub size: u64,
    /// Its hash.
    pub sha512: [u8; CONTENT_HASH_LEN],
    hold: Arc<()>,
}

impl World {
    /// `InstallPlugin`.
    pub(in crate::world) fn install_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::InstallPlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        self.owner_only(auth.user(), "installs plugins")?;
        plugins::check_install(request)?;
        let sha512 = request.sha512[..]
            .try_into()
            .map_err(|_| Reject::internal())?;
        let mut token = [0; UPLOAD_TOKEN_LEN];
        getrandom::fill(&mut token).map_err(|_| Reject::internal())?;
        let wait = u64::try_from(PLUGIN_UPLOAD_WAIT.as_millis()).unwrap_or(u64::MAX);
        let until = Timestamp(self.now.0.saturating_add(wait));
        self.nothing_on_its_way()?;
        self.plugin_desk()?.install = Some(Install {
            token: Some(token),
            by: auth.user(),
            reason: reason.to_owned(),
            size: request.size,
            sha512,
            until,
            ticket: None,
            found: None,
        });
        Ok(Reply::from(Payload::InstallPlugin(
            v2::InstallPluginResult {
                upload_token: token.to_vec().into(),
            },
        )))
    }

    fn nothing_on_its_way(&self) -> Result<(), Reject> {
        let install = self.plugins.as_ref().and_then(|desk| desk.install.as_ref());
        if install.is_some_and(Install::is_under_way) {
            return Err(Reject::plugin_conflict(
                PluginConflict::AnotherOnItsWay,
                "another package is on its way",
            ));
        }
        Ok(())
    }

    /// The package of a plugin that comes with the server is on its way from
    /// now on, as one is whose stream named its token.
    pub(super) fn begin_included(
        &mut self,
        by: UserId,
        reason: &str,
        included: &IncludedPlugin,
    ) -> Result<PluginTicket, Reject> {
        self.nothing_on_its_way()?;
        let ticket = PluginTicket {
            number: PluginNumber(self.next_id()),
            size: included.size,
            sha512: included.facts.sha512,
            hold: Arc::new(()),
        };
        self.plugin_desk()?.install = Some(Install {
            token: None,
            by,
            reason: reason.to_owned(),
            size: ticket.size,
            sha512: ticket.sha512,
            until: self.now,
            ticket: Some(Arc::downgrade(&ticket.hold)),
            found: None,
        });
        Ok(ticket)
    }

    /// An upload stream named a token: what it may bring, if that is the
    /// token of a package its member announced a moment ago.
    pub fn plugin_ticket(
        &mut self,
        session: SessionId,
        token: &[u8; UPLOAD_TOKEN_LEN],
        now: Timestamp,
    ) -> Option<PluginTicket> {
        let user = self.session_user(session)?;
        let number = PluginNumber(self.next_id());
        let install = self.plugins.as_mut()?.install.as_mut()?;
        let named = install.token == Some(*token) && install.by == user;
        if !named || install.ticket.is_some() || install.until < now {
            return None;
        }
        let hold = Arc::new(());
        install.ticket = Some(Arc::downgrade(&hold));
        Some(PluginTicket {
            number,
            size: install.size,
            sha512: install.sha512,
            hold,
        })
    }

    /// The package arrived and is one: whether it may go to its place.
    ///
    /// # Errors
    ///
    /// The status to refuse it with.
    pub fn plugin_checked(
        &mut self,
        ticket: &PluginTicket,
        found: PluginFacts,
    ) -> Result<(), v2::Status> {
        self.plugin_checked_inner(ticket, found)
            .map_err(Reject::into_status)
    }

    fn plugin_checked_inner(
        &mut self,
        ticket: &PluginTicket,
        found: PluginFacts,
    ) -> Result<(), Reject> {
        self.may_be_installed(ticket, &found)?;
        if let Some(install) = self.plugin_desk()?.install.as_mut() {
            install.found = Some(found);
        }
        Ok(())
    }

    /// Who announced the package may still install it, and there is room.
    fn may_be_installed(&self, ticket: &PluginTicket, found: &PluginFacts) -> Result<(), Reject> {
        let install = self.plugins.as_ref().and_then(|desk| desk.install.as_ref());
        let install = install
            .filter(|install| install.is_of(ticket) && install.sha512 == found.sha512)
            .ok_or_else(Reject::internal)?;
        self.owner_only(install.by, "installs plugins")?;
        if self.d.removed_plugins.contains_key(&found.id) {
            return Err(Reject::plugin_conflict(
                PluginConflict::StillRemoving,
                "the files of the plugin that was removed are still there: try again, \
                 or start the server again",
            ));
        }
        if !self.d.plugins.contains_key(&found.id) && self.d.plugins.len() >= MAX_PLUGINS {
            return Err(Reject::limit("the server has as many plugins as it may"));
        }
        Ok(())
    }

    /// The package is in its place: the plugin is there now, or is the new
    /// version. On an error the place has to be as it was before.
    pub fn plugin_placed(
        &mut self,
        ticket: &PluginTicket,
        now: Timestamp,
    ) -> (Result<PluginId, v2::Status>, Outcome) {
        self.begin(now);
        let result = self.plugin_placed_inner(ticket);
        (result.map_err(Reject::into_status), self.finish())
    }

    fn plugin_placed_inner(&mut self, ticket: &PluginTicket) -> Result<PluginId, Reject> {
        let install = self.plugin_desk()?.install.as_ref();
        let install = install.ok_or_else(Reject::internal)?;
        let (by, reason) = (install.by, install.reason.clone());
        let facts = install.found.clone().ok_or_else(Reject::internal)?;
        self.may_be_installed(ticket, &facts)?;

        let before = self.d.plugins.get(&facts.id).cloned();
        let mut changes = AuditChanges::new();
        let version = before.as_ref().map(|plugin| plugin.version.clone());
        changes.change("version", &version.unwrap_or_default(), &facts.version);
        changes.added("asks_for", facts.asked());
        let (plugin, dropped) = match before {
            Some(plugin) => self.updated(plugin, &facts, &mut changes),
            None => (self.installed(&facts, &mut changes), Vec::new()),
        };
        let target = AuditTarget::Plugin(plugin.number);
        let action = AuditAction::PluginInstalled;
        let mut entry = self.audit_entry(Some(by), action, target, changes, &reason);
        entry.target_name = plugin.id.to_string();
        self.store_plugin(plugin, &dropped, &[entry])?;
        let id = facts.id.clone();
        let desk = self.plugin_desk()?;
        desk.unreadable.remove(&id);
        desk.facts.insert(id.clone(), facts);
        Ok(id)
    }

    /// A plugin that was not there before. It works in every voice channel, if
    /// it can: the owner adds it, who sees all of them. Where it hears or reads
    /// is said one channel at a time.
    fn installed(&mut self, facts: &PluginFacts, changes: &mut AuditChanges) -> InstalledPlugin {
        let can = facts.channel_kinds().any(|kind| kind == ChannelKind::Voice);
        let voice = self
            .d
            .channels
            .values()
            .filter(|channel| can && !facts.overhears() && channel.kind == ChannelKind::Voice);
        let channels: BTreeSet<_> = voice.map(|channel| channel.id).collect();
        changes.added(CHANNELS_ADDED, channels.iter().map(|channel| channel.0));
        let mut plugin = InstalledPlugin {
            number: PluginNumber(self.next_id()),
            id: facts.id.clone(),
            version: facts.version.clone(),
            sha512: facts.sha512,
            enabled: false,
            off_because: None,
            approved: BTreeSet::new(),
            was_approved: false,
            channels,
            settings: BTreeMap::new(),
        };
        plugin.note_approval(facts);
        plugin
    }

    /// The plugin with another package, and the settings that go. What the
    /// owner approved stays as far as it is still asked for.
    fn updated(
        &self,
        mut plugin: InstalledPlugin,
        facts: &PluginFacts,
        changes: &mut AuditChanges,
    ) -> (InstalledPlugin, Vec<(String, Option<StoredValue>)>) {
        // Whoever has `ManageServer` turned it on in its channels. That it
        // hears or reads there is for the owner alone to say, once more.
        let before = self.package_state(&plugin.id).facts();
        let overheard = before.is_some_and(PluginFacts::overhears);
        if facts.overhears() && !overheard {
            let channels = core::mem::take(&mut plugin.channels);
            let channels = channels.iter().map(|channel| channel.0);
            changes.taken_out(CHANNELS_REMOVED, channels);
        }
        plugin.version.clone_from(&facts.version);
        plugin.sha512 = facts.sha512;
        plugin.approved.retain(|one| facts.asked().contains(one));
        plugin.note_approval(facts);
        let mut dropped = Vec::new();
        plugin.settings.retain(|key, value| {
            let stays = facts.still_holds(key, value);
            if !stays {
                let field = setting_field(key);
                match value {
                    SettingValue::Plain(value) => changes.removed(&field, value),
                    SettingValue::Secret => changes.secret(&field),
                }
                dropped.push((key.clone(), None));
            }
            stays
        });
        (plugin, dropped)
    }
}
