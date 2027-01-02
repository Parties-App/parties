//! Plugins and their settings.

use parties_proto::plugins::{ListedPlugin, PluginListing};
use parties_proto::v2::{
    Activity, PluginAbility, PluginIncluded, PluginLogLine, PluginSetting, PluginSettingKind,
    PluginUsage,
};

use super::{NONE, columns, fields, named, text_or_none, yes_no};
use crate::output::{Names, PluginOutput};
use crate::render::json::plugins::{line_of, log_source_name, setting_kind_name, state_name};
use crate::text::{duration, time, visible};

/// What stands before the plugins that come with the server.
const INCLUDED: &str =
    "\nThese come with the server. `plugins install ID` adds one, or updates it:\n";

const READING: &str = "\nThe server has just started and still reads the plugins it comes with: \
                       list them again in a moment.\n";

const HEADERS: [&str; 5] = ["ID", "NAME", "VERSION", "ON", "STATE"];

pub(super) fn output(names: &Names, output: &PluginOutput) -> String {
    match output {
        PluginOutput::List(listing) => list(names, listing),
        PluginOutput::One(plugin) => one(names, plugin),
        PluginOutput::Log(lines) => lines.iter().map(log_line).collect(),
        PluginOutput::Activities(running) => activities(names, running),
    }
}

fn activities(names: &Names, running: &[Activity]) -> String {
    let rows: Vec<Vec<String>> = running
        .iter()
        .map(|activity| {
            let line = activity.status.as_ref().map(line_of);
            vec![
                activity.id.to_string(),
                visible(&activity.plugin_id).into_owned(),
                named(&names.channels, activity.channel_id),
                named(&names.members, activity.started_by),
                text_or_none(&line.unwrap_or_default()),
            ]
        })
        .collect();
    columns(&["ID", "PLUGIN", "CHANNEL", "STARTED BY", "STATUS"], &rows)
}

fn log_line(line: &PluginLogLine) -> String {
    let who = log_source_name(line.source());
    format!("{}  {who:<6}  {}\n", time(line.at_ms), visible(&line.text))
}

/// Every plugin on a line, and behind them what comes with the server.
fn list(names: &Names, listing: &PluginListing) -> String {
    let rows: Vec<Vec<String>> = listing
        .plugins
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
    for plugin in &listing.plugins {
        text.push('\n');
        text.push_str(&one(names, plugin));
    }
    if !listing.included.is_empty() {
        text.push_str(INCLUDED);
    }
    for included in &listing.included {
        text.push('\n');
        text.push_str(&one_included(included));
    }
    if listing.is_reading_included {
        text.push_str(READING);
    }
    text
}

fn one_included(included: &PluginIncluded) -> String {
    fields(&[
        ("id", visible(&included.id).into_owned()),
        ("name", text_or_none(&included.name)),
        ("summary", text_or_none(&included.summary)),
        ("publisher", text_or_none(&included.publisher)),
        ("version", text_or_none(&included.version)),
        (
            "replaces the installed one",
            yes_no(included.replaces_installed),
        ),
        ("size", format!("{} MiB", mebibytes(included.size))),
        ("asks for", capabilities(&included.abilities)),
    ])
}

/// What plugins ask for, in writing.
fn capabilities<'a>(abilities: impl IntoIterator<Item = &'a PluginAbility>) -> String {
    let written = abilities.into_iter().map(|one| one.capability.as_str());
    text_or_none(&written.collect::<Vec<_>>().join(", "))
}

const fn mebibytes(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 20)
}

/// What a plugin takes, in whole MiB: enough for whoever looks for the one
/// that takes too much.
fn usage(usage: &PluginUsage) -> String {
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
    let unapproved = info.abilities.iter().filter(|one| !one.approved);
    let mut channels: Vec<String> = info
        .channel_ids
        .iter()
        .map(|channel| named(&names.channels, *channel))
        .collect();
    if info.works_elsewhere {
        channels.push("others you do not see".to_owned());
    }
    let mut text = fields(&[
        ("id", visible(&info.id).into_owned()),
        ("name", text_or_none(&info.name)),
        ("summary", text_or_none(&info.summary)),
        ("publisher", text_or_none(&info.publisher)),
        ("notice", text_or_none(&info.notice)),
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
        (
            "files",
            info.folder_size.map_or_else(
                || NONE.to_owned(),
                |size| format!("{} MiB", mebibytes(size)),
            ),
        ),
        ("asks for", capabilities(&info.abilities)),
        ("not approved", capabilities(unapproved)),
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
            &["SETTING", "KIND", "REQUIRED", "VALUE", "WHAT", "HINT"],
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
        let values = setting.choices.iter().map(|choice| visible(&choice.value));
        kind = format!("{kind}: {}", values.collect::<Vec<_>>().join(", "));
    }
    vec![
        visible(&setting.key).into_owned(),
        kind,
        yes_no(setting.required),
        value,
        text_or_none(&setting.label),
        text_or_none(&setting.hint),
    ]
}

#[cfg(test)]
mod tests {
    use parties_proto::v2::plugin_argument::Value as Argument;
    use parties_proto::v2::plugin_text::Kind;
    use parties_proto::v2::{
        ActivityStatus, PluginArgument, PluginInfo, PluginLogSource, PluginMessage, PluginMoment,
        PluginMomentPart, PluginState, PluginText,
    };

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
        plugin.info.folder_size = Some(5 << 20);
        plugin.info.works_elsewhere = true;
        let shown = one(&Names::default(), &plugin);
        for part in ["failed", "30s", "5 MiB", "others you do not see"] {
            assert!(shown.contains(part), "{shown}");
        }
    }

    /// The owner sees there what they can add, and how.
    #[test]
    fn what_comes_with_the_server_stands_behind_the_plugins() {
        let mut listing = PluginListing::default();
        let shown = |listing| super::output(&Names::default(), &PluginOutput::List(listing));
        assert!(!shown(listing.clone()).contains("come with the server"));
        listing.included.push(PluginIncluded {
            id: "org.example.quiz".to_owned(),
            name: "Qu\u{1b}[2Jiz".to_owned(),
            version: "1.2.0".to_owned(),
            size: (1 << 20) + 1,
            abilities: vec![PluginAbility {
                capability: "chat-post".to_owned(),
                ..PluginAbility::default()
            }],
            replaces_installed: true,
            ..PluginIncluded::default()
        });
        let shown = shown(listing);
        assert!(!shown.contains('\u{1b}'));
        for part in [
            "plugins install ID",
            "org.example.quiz",
            "1.2.0",
            "2 MiB",
            "chat-post",
        ] {
            assert!(shown.contains(part), "{shown}");
        }
        let mut lines = shown.lines();
        let replaces = lines.find(|line| line.starts_with("replaces the installed one"));
        assert!(
            replaces.is_some_and(|line| line.ends_with("yes")),
            "{shown}"
        );
    }

    /// Nothing is there yet, and that does not mean that nothing comes.
    #[test]
    fn a_server_that_still_reads_what_it_comes_with_is_not_shown_as_one_without() {
        let mut listing = PluginListing::default();
        let shown = |listing| super::output(&Names::default(), &PluginOutput::List(listing));
        assert!(!shown(listing.clone()).contains("in a moment"));
        listing.is_reading_included = true;
        assert!(shown(listing).contains("in a moment"));
    }

    /// The line of an activity is the plugin's as well.
    #[test]
    fn an_activity_is_a_row_with_its_channel_who_started_it_and_its_line() {
        let argument = |name: &str, value| PluginArgument {
            name: name.to_owned(),
            value: Some(value),
        };
        // All of it, whichever part a client would show.
        let since = PluginMoment {
            at_ms: 1_800_000_000_000,
            part: PluginMomentPart::Time.into(),
        };
        let message = PluginMessage {
            id: "playing".to_owned(),
            arguments: vec![
                argument("who", Argument::MemberId(7)),
                argument("what", Argument::Text("a\u{1b}[2Jsong\n".to_owned())),
                argument("part", Argument::Number(1.5)),
                argument("since", Argument::Moment(since)),
            ],
        };
        let names = Names {
            channels: [(4, "Stage".to_owned())].into(),
            members: [(7, "Mila".to_owned())].into(),
            ..Names::default()
        };
        let activity = Activity {
            id: 9,
            plugin_id: "org.example.music".to_owned(),
            channel_id: 4,
            started_by: 7,
            status: Some(ActivityStatus {
                text: Some(PluginText {
                    kind: Some(Kind::Message(message)),
                }),
                progress: None,
            }),
        };
        let bare = Activity {
            status: None,
            ..activity.clone()
        };
        let output = PluginOutput::Activities(vec![activity, bare]);
        let shown = super::output(&names, &output);
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(lines.len(), 3, "{shown}");
        assert!(!shown.contains('\u{1b}'));
        for part in ["9 ", "org.example.music", "Stage (4)", "Mila (7)"] {
            assert!(lines[1].contains(part), "{shown}");
        }
        assert!(lines[1].contains("playing who=member 7 what=a"), "{shown}");
        let end = "part=1.5 since=2027-01-15 08:00:00Z";
        assert!(lines[1].ends_with(end), "{shown}");
        assert!(lines[2].ends_with(NONE), "{shown}");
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
