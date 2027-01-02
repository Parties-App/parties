//! Strategies for plugins.

use parties_proto::v2::{
    Activity, ActivityEnded, ActivityStarted, ActivityStatus, ActivityUpdated, ApprovePlugin,
    ConfigurePlugin, EnablePlugin, EndActivity, FetchPluginLog, InstallIncludedPlugin,
    InstallPlugin, ListPlugins, Plugin, PluginAbility, PluginArgument, PluginChanged, PluginChoice,
    PluginEntry, PluginIncluded, PluginInfo, PluginMessage, PluginMoment, PluginPage, PluginPart,
    PluginReach, PluginRemoved, PluginSecret, PluginSetting, PluginSettingChange, PluginText,
    PluginTimed, PluginUsage, RemovePlugin, RunCommand, RunCommandResult, SetPluginChannels,
    StartActivity, StartActivityResult, client_frame, event, plugin_argument, plugin_entry,
    plugin_setting_change, plugin_text, response,
};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;

use super::{blob, enumeration, id, text};

fn part() -> impl Strategy<Value = PluginPart> {
    (blob(64), any::<u64>()).prop_map(|(sha512, size)| PluginPart { sha512, size })
}

/// A plugin that runs.
pub fn plugin() -> BoxedStrategy<Plugin> {
    (
        (text(64), text(20), enumeration()),
        (option::of(part()), option::of(part()), option::of(part())),
        vec(text(32), 0..4),
        (vec(id(), 0..6), any::<bool>()),
    )
        .prop_map(
            |((id, version, opens), (face, assets, code), commands, (channel_ids, plays_sound))| {
                Plugin {
                    id,
                    version,
                    opens,
                    face,
                    assets,
                    code,
                    commands,
                    channel_ids,
                    plays_sound,
                }
            },
        )
        .boxed()
}

fn change() -> impl Strategy<Value = PluginSettingChange> {
    let value = option::of(prop_oneof![
        text(100).prop_map(plugin_setting_change::Value::Text),
        text(100).prop_map(|value| plugin_setting_change::Value::Secret(PluginSecret { value })),
    ]);
    (text(32), value).prop_map(|(key, value)| PluginSettingChange { key, value })
}

/// A text of a plugin.
fn plugin_text() -> impl Strategy<Value = PluginText> {
    let value = option::of(prop_oneof![
        text(100).prop_map(plugin_argument::Value::Text),
        (-1e9..1e9_f64).prop_map(plugin_argument::Value::Number),
        id().prop_map(plugin_argument::Value::MemberId),
        (any::<u64>(), enumeration()).prop_map(|(at_ms, part)| {
            plugin_argument::Value::Moment(PluginMoment { at_ms, part })
        }),
    ]);
    let argument = (text(32), value).prop_map(|(name, value)| PluginArgument { name, value });
    let message = (text(64), vec(argument, 0..4))
        .prop_map(|(id, arguments)| plugin_text::Kind::Message(PluginMessage { id, arguments }));
    option::of(prop_oneof![
        text(100).prop_map(plugin_text::Kind::Plain),
        message
    ])
    .prop_map(|kind| PluginText { kind })
}

fn status() -> impl Strategy<Value = ActivityStatus> {
    let timed = (any::<u64>(), any::<u64>(), option::of(any::<u64>()));
    let timed = timed.prop_map(|(start_ms, end_ms, paused_at_ms)| PluginTimed {
        start_ms,
        end_ms,
        paused_at_ms,
    });
    (option::of(plugin_text()), option::of(timed))
        .prop_map(|(text, progress)| ActivityStatus { text, progress })
}

/// An activity of a plugin.
pub fn activity() -> BoxedStrategy<Activity> {
    (id(), text(64), id(), id(), option::of(status()))
        .prop_map(|(id, plugin_id, channel_id, started_by, status)| Activity {
            id,
            plugin_id,
            channel_id,
            started_by,
            status,
        })
        .boxed()
}

/// What members and those who administer ask.
pub fn plugin_request() -> BoxedStrategy<client_frame::Body> {
    prop_oneof![
        (any::<u64>(), blob(64)).prop_map(|(size, sha512)| {
            client_frame::Body::InstallPlugin(InstallPlugin { size, sha512 })
        }),
        (text(64), blob(64), blob(64)).prop_map(|(plugin_id, sha512, installed_sha512)| {
            client_frame::Body::InstallIncludedPlugin(InstallIncludedPlugin {
                plugin_id,
                sha512,
                installed_sha512,
            })
        }),
        (text(64), text(20), vec(text(60), 0..6), blob(64)).prop_map(
            |(plugin_id, version, capabilities, sha512)| {
                client_frame::Body::ApprovePlugin(ApprovePlugin {
                    plugin_id,
                    version,
                    capabilities,
                    sha512,
                })
            }
        ),
        (text(64), vec(change(), 0..6)).prop_map(|(plugin_id, changes)| {
            client_frame::Body::ConfigurePlugin(ConfigurePlugin { plugin_id, changes })
        }),
        (text(64), vec(id(), 0..6)).prop_map(|(plugin_id, channel_ids)| {
            client_frame::Body::SetPluginChannels(SetPluginChannels {
                plugin_id,
                channel_ids,
            })
        }),
        (text(64), any::<bool>()).prop_map(|(plugin_id, enabled)| {
            client_frame::Body::EnablePlugin(EnablePlugin { plugin_id, enabled })
        }),
        (text(64), any::<bool>()).prop_map(|(plugin_id, keep_files)| {
            client_frame::Body::RemovePlugin(RemovePlugin {
                plugin_id,
                keep_files,
            })
        }),
        text(64).prop_map(|plugin_id| {
            client_frame::Body::FetchPluginLog(FetchPluginLog { plugin_id })
        }),
        (text(64), id()).prop_map(|(plugin_id, channel_id)| {
            client_frame::Body::StartActivity(StartActivity {
                plugin_id,
                channel_id,
            })
        }),
        id().prop_map(|activity_id| {
            client_frame::Body::EndActivity(EndActivity { activity_id })
        }),
        (text(64), id(), text(32), text(200)).prop_map(
            |(plugin_id, channel_id, name, arguments)| {
                client_frame::Body::RunCommand(RunCommand {
                    plugin_id,
                    channel_id,
                    name,
                    arguments,
                })
            }
        ),
    ]
    .boxed()
}

/// The events of plugins.
pub fn plugin_event() -> BoxedStrategy<event::Body> {
    prop_oneof![
        option::of(plugin())
            .prop_map(|plugin| event::Body::PluginChanged(PluginChanged { plugin })),
        text(64).prop_map(|plugin_id| event::Body::PluginRemoved(PluginRemoved { plugin_id })),
        (option::of(activity()), any::<u64>()).prop_map(|(activity, party_time_ms)| {
            event::Body::ActivityStarted(ActivityStarted {
                activity,
                party_time_ms,
            })
        }),
        (id(), option::of(status()), any::<u64>()).prop_map(
            |(activity_id, status, party_time_ms)| {
                event::Body::ActivityUpdated(ActivityUpdated {
                    activity_id,
                    status,
                    party_time_ms,
                })
            }
        ),
        (id(), any::<u64>()).prop_map(|(activity_id, ended_by)| {
            event::Body::ActivityEnded(ActivityEnded {
                activity_id,
                ended_by,
            })
        }),
    ]
    .boxed()
}

fn usage() -> impl Strategy<Value = PluginUsage> {
    any::<[u64; 6]>().prop_map(
        |[
            memory,
            memory_limit,
            disk,
            disk_limit,
            processor_ms,
            running_ms,
        ]| PluginUsage {
            memory,
            memory_limit,
            disk,
            disk_limit,
            processor_ms,
            running_ms,
        },
    )
}

fn ability() -> impl Strategy<Value = PluginAbility> {
    let reach = (enumeration(), text(60), any::<bool>(), any::<u32>());
    let reach = reach.prop_map(|(transport, host, below, port)| PluginReach {
        transport,
        host,
        below,
        port,
    });
    (
        (enumeration(), text(60), any::<bool>()),
        (vec(text(32), 0..4), any::<u64>(), option::of(reach)),
    )
        .prop_map(
            |((kind, capability, approved), (commands, disk, network))| PluginAbility {
                kind,
                capability,
                approved,
                commands,
                disk,
                network,
            },
        )
}

fn info() -> impl Strategy<Value = PluginInfo> {
    (
        (text(64), text(20), text(64), text(200), text(64)),
        (any::<bool>(), enumeration(), text(60), enumeration()),
        (option::of(usage()), any::<u64>(), text(200), blob(64)),
        (vec(ability(), 0..6), any::<bool>(), vec(id(), 0..6)),
        (
            option::of(any::<u64>()),
            any::<bool>(),
            vec(enumeration(), 0..3),
        ),
    )
        .prop_map(
            |(
                (id, version, name, summary, publisher),
                (enabled, state, reason, cause),
                (usage, retry_in_ms, notice, sha512),
                (abilities, is_update, channel_ids),
                (folder_size, works_elsewhere, channel_kinds),
            )| PluginInfo {
                id,
                version,
                name,
                summary,
                publisher,
                enabled,
                state,
                reason,
                channel_ids,
                usage,
                retry_in_ms,
                notice,
                cause,
                abilities,
                is_update,
                sha512,
                folder_size,
                works_elsewhere,
                channel_kinds,
            },
        )
}

fn included() -> impl Strategy<Value = PluginIncluded> {
    (
        (text(64), text(20), text(64), text(200), text(64)),
        (any::<u64>(), blob(64), vec(ability(), 0..6), any::<bool>()),
    )
        .prop_map(
            |(
                (id, version, name, summary, publisher),
                (size, sha512, abilities, replaces_installed),
            )| {
                PluginIncluded {
                    id,
                    version,
                    name,
                    summary,
                    publisher,
                    size,
                    sha512,
                    abilities,
                    replaces_installed,
                }
            },
        )
}

fn choice() -> impl Strategy<Value = PluginChoice> {
    (text(32), text(200)).prop_map(|(value, label)| PluginChoice { value, label })
}

fn setting() -> impl Strategy<Value = PluginSetting> {
    (
        (text(32), text(200), text(200), enumeration()),
        (any::<bool>(), any::<bool>(), text(200), any::<u32>()),
        (-1e9..1e9_f64, -1e9..1e9_f64, 0.0..1e3_f64),
        (vec(choice(), 0..5), any::<bool>()),
    )
        .prop_map(
            |(
                (key, label, hint, kind),
                (required, is_set, value, most_chars),
                (least, most, step),
                (choices, is_missing),
            )| PluginSetting {
                key,
                label,
                kind,
                required,
                is_set,
                value,
                most_chars,
                least,
                most,
                step,
                choices,
                hint,
                is_missing,
            },
        )
}

/// What starting an activity and giving a command answer with.
pub fn plugin_result() -> BoxedStrategy<response::Payload> {
    prop_oneof![
        id().prop_map(|activity_id| {
            response::Payload::StartActivity(StartActivityResult { activity_id })
        }),
        (enumeration(), option::of(plugin_text())).prop_map(|(outcome, text)| {
            response::Payload::RunCommand(RunCommandResult { outcome, text })
        }),
    ]
    .boxed()
}

/// `ListPlugins`.
pub fn list_plugins() -> BoxedStrategy<client_frame::Body> {
    text(20)
        .prop_map(|language| client_frame::Body::ListPlugins(ListPlugins { language }))
        .boxed()
}

/// The page of `ListPlugins`.
pub fn plugin_page() -> BoxedStrategy<response::Payload> {
    let kind = option::of(prop_oneof![
        info().prop_map(plugin_entry::Kind::Plugin),
        setting().prop_map(plugin_entry::Kind::Setting),
        included().prop_map(plugin_entry::Kind::Included),
    ]);
    let entries = vec(kind.prop_map(|kind| PluginEntry { kind }), 0..12);
    (entries, any::<bool>())
        .prop_map(|(entries, is_reading_included)| {
            response::Payload::ListPlugins(PluginPage {
                entries,
                is_reading_included,
            })
        })
        .boxed()
}
