//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::plugin_argument::Value as Argument;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{
    Activity, ActivityStatus, PluginAbility, PluginCause, PluginIncluded, PluginLogLine,
    PluginLogSource, PluginSetting, PluginSettingKind, PluginState, PluginUsage,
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

/// The name of why a plugin is off or failed.
const fn cause_name(cause: PluginCause) -> Option<&'static str> {
    Some(match cause {
        PluginCause::Unspecified => return None,
        PluginCause::TurnedOff => "turned_off",
        PluginCause::EndedPreparing => "ended_preparing",
        PluginCause::EndedOften => "ended_often",
        PluginCause::NoRoom => "no_room",
        PluginCause::Fault => "fault",
        PluginCause::Server => "server",
        PluginCause::Memory => "memory",
        PluginCause::NoAnswer => "no_answer",
    })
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
    let choices = setting.choices.iter().map(|choice| &choice.value);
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
        "choices": choices.collect::<Vec<_>>(),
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
        PluginOutput::List(list) => json!({
            "plugins": list.plugins.iter().map(plugin).collect::<Vec<_>>(),
            "included": list.included.iter().map(included).collect::<Vec<_>>(),
            "is_reading_included": list.is_reading_included,
        }),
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

fn written(ability: &PluginAbility) -> &str {
    &ability.capability
}

fn included(included: &PluginIncluded) -> Value {
    json!({
        "id": included.id,
        "version": included.version,
        "name": included.name,
        "summary": included.summary,
        "publisher": included.publisher,
        "size": included.size,
        "capabilities": included.abilities.iter().map(written).collect::<Vec<_>>(),
        "replaces_installed": included.replaces_installed,
    })
}

fn plugin(plugin: &ListedPlugin) -> Value {
    let info = &plugin.info;
    let abilities = info.abilities.iter();
    json!({
        "id": info.id,
        "version": info.version,
        "name": info.name,
        "summary": info.summary,
        "publisher": info.publisher,
        "notice": (!info.notice.is_empty()).then_some(&info.notice),
        "enabled": info.enabled,
        "state": state_name(info.state()),
        "cause": cause_name(info.cause()),
        "reason": info.reason,
        "retry_in_ms": (info.retry_in_ms > 0).then_some(info.retry_in_ms),
        "usage": info.usage.as_ref().map(usage),
        "capabilities": abilities.clone().map(written).collect::<Vec<_>>(),
        "unapproved": abilities.filter(|one| !one.approved).map(written).collect::<Vec<_>>(),
        "channel_ids": ids(&info.channel_ids),
        "works_elsewhere": info.works_elsewhere,
        "folder_size": info.folder_size,
        "settings": plugin.settings.iter().map(setting).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use parties_proto::plugins::PluginListing;

    use super::*;

    /// A script waits until the server has read what it comes with, and goes by
    /// this alone.
    #[test]
    fn a_list_says_whether_the_server_still_reads_what_it_comes_with() {
        for is_reading_included in [true, false] {
            let list = output(&PluginOutput::List(PluginListing {
                is_reading_included,
                ..PluginListing::default()
            }));
            assert_eq!(list["is_reading_included"], is_reading_included);
        }
    }

    #[test]
    fn what_comes_with_the_server_says_whether_it_replaces_what_is_installed() {
        for replaces_installed in [true, false] {
            let one = included(&PluginIncluded {
                replaces_installed,
                ..PluginIncluded::default()
            });
            assert_eq!(one["replaces_installed"], replaces_installed);
        }
    }
}
