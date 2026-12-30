//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{PluginLogLine, PluginSetting, PluginSettingKind, PluginUsage};

use super::{NONE, columns, fields, named, text_or_none, yes_no};
use crate::output::{Names, PluginOutput};
use crate::render::json::plugins::{log_source_name, setting_kind_name, state_name};
use crate::text::{duration, time, visible};

const HEADERS: [&str; 5] = ["ID", "NAME", "VERSION", "ON", "STATE"];

pub(super) fn output(names: &Names, output: &PluginOutput) -> String {
    match output {
        PluginOutput::List(plugins) => list(names, plugins),
        PluginOutput::One(plugin) => one(names, plugin),
        PluginOutput::Log(lines) => lines.iter().map(log_line).collect(),
    }
}

fn log_line(line: &PluginLogLine) -> String {
    let who = log_source_name(line.source());
    format!("{}  {who:<6}  {}\n", time(line.at_ms), visible(&line.text))
}

/// Every plugin on a line.
fn list(names: &Names, plugins: &[ListedPlugin]) -> String {
    let rows: Vec<Vec<String>> = plugins
        .iter()
        .map(|plugin| {
            let info = &plugin.info;
            vec![
                visible(&info.id).into_owned(),
                text_or_none(&info.name),
                text_or_none(&info.version),
                yes_no(info.enabled),
                state_name(info.state()).to_owned(),
            ]
        })
        .collect();
    let mut text = columns(&HEADERS, &rows);
    for plugin in plugins {
        text.push('\n');
        text.push_str(&one(names, plugin));
    }
    text
}

/// What a plugin takes, in whole MiB: enough for whoever looks for the one
/// that takes too much.
fn usage(usage: &PluginUsage) -> String {
    let mebibytes = |bytes: u64| bytes.div_ceil(1 << 20);
    format!(
        "{} of {} MiB of memory, {} of {} MiB of disk, the processor for {} of {}",
        mebibytes(usage.memory),
        mebibytes(usage.memory_limit),
        mebibytes(usage.disk),
        mebibytes(usage.disk_limit),
        duration(usage.processor_ms / 1000),
        duration(usage.running_ms / 1000),
    )
}

/// Everything about one plugin.
fn one(names: &Names, plugin: &ListedPlugin) -> String {
    let info = &plugin.info;
    let joined = |texts: &[String]| text_or_none(&texts.join(", "));
    let channels: Vec<String> = info
        .channel_ids
        .iter()
        .map(|channel| named(&names.channels, *channel))
        .collect();
    let mut text = fields(&[
        ("id", visible(&info.id).into_owned()),
        ("name", text_or_none(&info.name)),
        ("summary", text_or_none(&info.summary)),
        ("publisher", text_or_none(&info.publisher)),
        ("version", text_or_none(&info.version)),
        ("on", yes_no(info.enabled)),
        ("state", state_name(info.state()).to_owned()),
        ("reason", text_or_none(&info.reason)),
        (
            "tried again in",
            match info.retry_in_ms {
                0 => NONE.to_owned(),
                left => duration(left.div_ceil(1000)),
            },
        ),
        (
            "takes",
            info.usage.as_ref().map_or_else(|| NONE.to_owned(), usage),
        ),
        ("asks for", joined(&info.capabilities)),
        ("not approved", joined(&info.unapproved)),
        // Each name is made safe to print already.
        (
            "channels",
            if channels.is_empty() {
                NONE.to_owned()
            } else {
                channels.join(", ")
            },
        ),
    ]);
    if !plugin.settings.is_empty() {
        let rows: Vec<Vec<String>> = plugin.settings.iter().map(setting_row).collect();
        text.push_str(&columns(
            &["SETTING", "KIND", "REQUIRED", "VALUE", "WHAT"],
            &rows,
        ));
    }
    text
}

fn setting_row(setting: &PluginSetting) -> Vec<String> {
    let value = if setting.kind() != PluginSettingKind::Secret {
        text_or_none(&setting.value)
    } else if setting.is_set {
        "(a secret)".to_owned()
    } else {
        NONE.to_owned()
    };
    let mut kind = setting_kind_name(setting.kind()).to_owned();
    if !setting.choices.is_empty() {
        kind = format!("{kind}: {}", visible(&setting.choices.join(", ")));
    }
    vec![
        visible(&setting.key).into_owned(),
        kind,
        yes_no(setting.required),
        value,
        text_or_none(&setting.label),
    ]
}

#[cfg(test)]
mod tests {
    use parties_proto::v2::{PluginInfo, PluginLogSource, PluginState};

    use super::*;

    #[test]
    fn what_a_plugin_takes_and_when_it_is_tried_again_is_shown() {
        let mut plugin = ListedPlugin {
            info: PluginInfo {
                id: "org.example.music".to_owned(),
                state: PluginState::Running.into(),
                usage: Some(PluginUsage {
                    memory: 1,
                    memory_limit: 64 << 20,
                    disk: 3 << 20,
                    disk_limit: 128 << 20,
                    processor_ms: 2_500,
                    running_ms: 3_600_000,
                }),
                ..PluginInfo::default()
            },
            settings: Vec::new(),
        };
        let shown = one(&Names::default(), &plugin);
        let takes = "1 of 64 MiB of memory, 3 of 128 MiB of disk, the processor for 2s of 1h";
        assert!(shown.contains(takes), "{shown}");

        plugin.info.set_state(PluginState::Failed);
        plugin.info.usage = None;
        plugin.info.retry_in_ms = 29_001;
        let shown = one(&Names::default(), &plugin);
        assert!(shown.contains("failed") && shown.contains("30s"), "{shown}");
    }

    /// What a plugin writes comes from a stranger.
    #[test]
    fn a_line_of_a_log_is_one_line_and_moves_no_cursor() {
        let line = PluginLogLine {
            at_ms: 1000,
            source: PluginLogSource::Error.into(),
            text: "one\u{1b}[2J\ntwo".to_owned(),
        };
        let output = PluginOutput::Log(vec![line]);
        let shown = super::output(&Names::default(), &output);
        assert!(shown.starts_with("1970-01-01 00:00:01Z  error   one"));
        assert_eq!(shown.lines().count(), 1);
        assert!(!shown.contains('\u{1b}'));
    }
}
