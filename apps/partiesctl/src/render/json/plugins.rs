//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{PluginSetting, PluginSettingKind, PluginState};
use serde_json::{Value, json};

use super::ids;

/// The name of the state of a plugin.
pub(in crate::render) const fn state_name(state: PluginState) -> &'static str {
    match state {
        PluginState::Unspecified => "unspecified",
        PluginState::Off => "off",
        PluginState::NeedsApproval => "needs_approval",
        PluginState::NeedsSettings => "needs_settings",
        PluginState::InstallAgain => "install_again",
        PluginState::Waiting => "waiting",
        PluginState::Checking => "checking",
        PluginState::Unreadable => "unreadable",
    }
}

/// The name of what a setting holds.
pub(in crate::render) const fn setting_kind_name(kind: PluginSettingKind) -> &'static str {
    match kind {
        PluginSettingKind::Unspecified => "unspecified",
        PluginSettingKind::Text => "text",
        PluginSettingKind::Secret => "secret",
        PluginSettingKind::Number => "number",
        PluginSettingKind::Toggle => "toggle",
        PluginSettingKind::Choice => "choice",
        PluginSettingKind::Roles => "roles",
    }
}

fn setting(setting: &PluginSetting) -> Value {
    let shown = !setting.value.is_empty() && setting.kind() != PluginSettingKind::Secret;
    json!({
        "key": setting.key,
        "label": setting.label,
        "kind": setting_kind_name(setting.kind()),
        "required": setting.required,
        "is_set": setting.is_set,
        "value": shown.then_some(&setting.value),
        "most_chars": setting.most_chars,
        "least": setting.least,
        "most": setting.most,
        "step": setting.step,
        "choices": setting.choices,
    })
}

pub(super) fn plugin(plugin: &ListedPlugin) -> Value {
    let info = &plugin.info;
    json!({
        "id": info.id,
        "version": info.version,
        "name": info.name,
        "summary": info.summary,
        "publisher": info.publisher,
        "enabled": info.enabled,
        "state": state_name(info.state()),
        "reason": info.reason,
        "capabilities": info.capabilities,
        "unapproved": info.unapproved,
        "channel_ids": ids(&info.channel_ids),
        "settings": plugin.settings.iter().map(setting).collect::<Vec<_>>(),
    })
}
