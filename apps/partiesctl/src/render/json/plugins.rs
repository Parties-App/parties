//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    PluginLogLine, PluginLogSource, PluginSetting, PluginSettingKind, PluginState, PluginUsage,
};
use serde_json::{Value, json};

use super::ids;
use crate::output::PluginOutput;

/// The name of the state of a plugin.
pub(in crate::render) const fn state_name(state: PluginState) -> &'static str {
    match state {
        PluginState::Unspecified => "unspecified",
        PluginState::Off => "off",
        PluginState::NeedsApproval => "needs_approval",
        PluginState::NeedsSettings => "needs_settings",
        PluginState::InstallAgain => "install_again",
        PluginState::Preparing => "preparing",
        PluginState::Running => "running",
        PluginState::Failed => "failed",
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

/// The name of whoever wrote a line of a log.
pub(in crate::render) const fn log_source_name(source: PluginLogSource) -> &'static str {
    match source {
        PluginLogSource::Unspecified => "unspecified",
        PluginLogSource::Output => "output",
        PluginLogSource::Error => "error",
        PluginLogSource::Server => "server",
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

fn usage(usage: &PluginUsage) -> Value {
    json!({
        "memory": usage.memory,
        "memory_limit": usage.memory_limit,
        "disk": usage.disk,
        "disk_limit": usage.disk_limit,
        "processor_ms": usage.processor_ms,
        "running_ms": usage.running_ms,
    })
}

fn log_line(line: &PluginLogLine) -> Value {
    json!({
        "at_ms": line.at_ms,
        "source": log_source_name(line.source()),
        "text": line.text,
    })
}

pub(super) fn output(output: &PluginOutput) -> Value {
    match output {
        PluginOutput::List(list) => {
            json!({ "plugins": list.iter().map(plugin).collect::<Vec<_>>() })
        }
        PluginOutput::One(one) => json!({ "plugin": plugin(one) }),
        PluginOutput::Log(lines) => {
            json!({ "lines": lines.iter().map(log_line).collect::<Vec<_>>() })
        }
    }
}

fn plugin(plugin: &ListedPlugin) -> Value {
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
        "retry_in_ms": (info.retry_in_ms > 0).then_some(info.retry_in_ms),
        "usage": info.usage.as_ref().map(usage),
        "capabilities": info.capabilities,
        "unapproved": info.unapproved,
        "channel_ids": ids(&info.channel_ids),
        "settings": plugin.settings.iter().map(setting).collect::<Vec<_>>(),
    })
}
