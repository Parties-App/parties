//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::plugin_argument::Value as Argument;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{
    Activity, ActivityStatus, PluginLogLine, PluginLogSource, PluginSetting, PluginSettingKind,
    PluginState, PluginUsage,
};
use serde_json::{Value, json};

use super::{id, ids};
use crate::output::PluginOutput;
use crate::text::time;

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
        "hint": (!setting.hint.is_empty()).then_some(&setting.hint),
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
        PluginOutput::Activities(activities) => {
            json!({ "activities": activities.iter().map(activity).collect::<Vec<_>>() })
        }
    }
}

fn activity(activity: &Activity) -> Value {
    json!({
        "id": id(activity.id),
        "plugin_id": activity.plugin_id,
        "channel_id": id(activity.channel_id),
        "started_by": id(activity.started_by),
        "status": activity.status.as_ref().map(line_of),
    })
}

/// The line of an activity. A text the plugin has in several languages is in
/// its package, which this program does not have: that one is its name there
/// with what is put into it.
pub(in crate::render) fn line_of(status: &ActivityStatus) -> String {
    let text = status.text.as_ref().and_then(|text| text.kind.as_ref());
    match text {
        None => String::new(),
        Some(Kind::Plain(text)) => text.clone(),
        Some(Kind::Message(message)) => {
            let arguments = message.arguments.iter();
            let arguments = arguments.map(|argument| {
                let value = match &argument.value {
                    None => String::new(),
                    Some(Argument::Text(text)) => text.clone(),
                    Some(Argument::Number(number)) => number.to_string(),
                    Some(Argument::MemberId(member)) => format!("member {member}"),
                    Some(Argument::Moment(moment)) => time(moment.at_ms),
                };
                format!(" {}={value}", argument.name)
            });
            format!("{}{}", message.id, arguments.collect::<String>())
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
        "notice": (!info.notice.is_empty()).then_some(&info.notice),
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
