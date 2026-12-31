//! What the owner sets for a plugin
//! (`docs/architecture/21-plugins.md` section 8).

use parties_perm::RoleId;
use parties_plugin_api::manifest::{Setting, SettingKind};
use parties_proto::plugins;
use parties_proto::v2;
use parties_proto::v2::plugin_setting_change::Value;

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::audit::{AuditAction, AuditChanges, AuditTarget};
use crate::plugins::{Secret, SettingValue};
use crate::storage::StoredValue;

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
}
