//! What the owner sets for a plugin
//! (`docs/architecture/21-plugins.md` section 8).

use parties_perm::RoleId;
use parties_plugin_api::manifest::{Setting, SettingKind};
use parties_proto::limits::MAX_AUDIT_CHANGES;
use parties_proto::plugins;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, PluginSettingFault};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::audit::{AuditAction, AuditChanges, AuditTarget};
use crate::plugins::{InstalledPlugin, Secret, SettingValue};
use crate::storage::StoredValue;

/// How many settings one entry of the log names. That a local session did it
/// takes the place of one.
const SETTINGS_IN_AN_ENTRY: usize = MAX_AUDIT_CHANGES - 1;

/// The field of an audit entry that names a setting. A key of a manifest
/// alone could pass for a field of ours.
pub(super) fn setting_field(key: &str) -> String {
    format!("setting.{key}")
}

impl World {
    /// `ConfigurePlugin`.
    pub(in crate::world) fn configure_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::ConfigurePlugin,
        reason: &str,
    ) -> Result<Reply, Reject> {
        plugins::check_configure(request)?;
        let mut plugin = self.plugin_named(&request.plugin_id)?;
        let mut values = Vec::new();
        let mut log = Vec::new();
        for some in request.changes.chunks(SETTINGS_IN_AN_ENTRY) {
            let mut changes = AuditChanges::new();
            for change in some {
                let value = self.change_setting(&mut plugin, change, &mut changes)?;
                values.push((change.key.clone(), value));
            }
            if !changes.is_empty() {
                log.push(changes);
            }
        }
        if log.is_empty() {
            return Ok(Reply::Empty);
        }
        let target = AuditTarget::Plugin(plugin.number);
        let entries = log.into_iter().map(|changes| {
            self.audit_by(auth, AuditAction::PluginConfigured, target, changes, reason)
        });
        let entries: Vec<_> = entries.collect();
        let id = plugin.id.clone();
        self.store_plugin(plugin, &values, &entries)?;
        self.plugin_configured(&id);
        Ok(Reply::Empty)
    }

    /// Changes one setting of `plugin`, and gives what is to be written of it.
    fn change_setting(
        &self,
        plugin: &mut InstalledPlugin,
        change: &v2::PluginSettingChange,
        changes: &mut AuditChanges,
    ) -> Result<Option<StoredValue>, Reject> {
        let facts = self.plugin_facts(plugin)?;
        let setting = facts.setting(&change.key).ok_or_else(|| {
            let fault = PluginSettingFault::Unknown;
            Reject::setting(&change.key, fault, "the plugin has no such setting")
        })?;
        let value = self.read_value(setting, change.value.as_ref())?;
        let field = setting_field(&setting.key);
        match (plugin.settings.get(&setting.key), &value) {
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
        let kept = value.as_ref().map(|value| match value {
            StoredValue::Plain(value) => SettingValue::Plain(value.clone()),
            StoredValue::Secret(_) => SettingValue::Secret,
        });
        match kept {
            Some(kept) => plugin.settings.insert(setting.key.clone(), kept),
            None => plugin.settings.remove(&setting.key),
        };
        Ok(value)
    }

    /// The value a request gives a setting, as it is kept. No error says
    /// what the value was.
    fn read_value(
        &self,
        setting: &Setting,
        value: Option<&Value>,
    ) -> Result<Option<StoredValue>, Reject> {
        let refused = |fault, message: &str| Err(Reject::setting(&setting.key, fault, message));
        let is_secret = matches!(setting.kind, SettingKind::Secret { .. });
        let text = match value {
            None => return Ok(None),
            Some(Value::Text(text)) if !is_secret => text,
            Some(Value::Secret(secret)) if is_secret => &secret.value,
            Some(Value::Text(_)) => {
                return refused(PluginSettingFault::Kind, "it is a secret");
            }
            Some(Value::Secret(_)) => {
                return refused(PluginSettingFault::Kind, "it is no secret");
            }
        };
        let kept = match setting.kind.read(text) {
            Ok(kept) => kept,
            Err(error) => return refused(error.fault(), &error.to_string()),
        };
        if is_secret {
            return Ok(Some(StoredValue::Secret(Secret::new(kept))));
        }
        let mut roles = kept.split(',').filter_map(|id| id.parse().ok()).map(RoleId);
        if setting.kind == SettingKind::Roles && !roles.all(|role| self.d.roles.contains_key(&role))
        {
            return refused(PluginSettingFault::NoSuchRole, "one of the roles is gone");
        }
        Ok(Some(StoredValue::Plain(kept)))
    }
}
