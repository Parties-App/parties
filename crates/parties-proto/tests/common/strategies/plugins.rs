//! Strategies for plugins.

use parties_proto::v2::{
    ApprovePlugin, ConfigurePlugin, EnablePlugin, FetchPluginLog, InstallPlugin, Plugin,
    PluginChanged, PluginEntry, PluginInfo, PluginPage, PluginPart, PluginRemoved, PluginSecret,
    PluginSetting, PluginSettingChange, PluginUsage, RemovePlugin, SetPluginChannels, client_frame,
    event, plugin_entry, plugin_setting_change, response,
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
    )
        .prop_map(
            |((id, version, opens), (face, assets, code), commands)| Plugin {
                id,
                version,
                opens,
                face,
                assets,
                code,
                commands,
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

/// What the owner and those who administer ask.
pub fn plugin_request() -> BoxedStrategy<client_frame::Body> {
    prop_oneof![
        (any::<u64>(), blob(64)).prop_map(|(size, sha512)| {
            client_frame::Body::InstallPlugin(InstallPlugin { size, sha512 })
        }),
        (text(64), text(20), vec(text(60), 0..6)).prop_map(|(plugin_id, version, capabilities)| {
            client_frame::Body::ApprovePlugin(ApprovePlugin {
                plugin_id,
                version,
                capabilities,
            })
        }),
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
    ]
    .boxed()
}

/// The events of plugins.
pub fn plugin_event() -> BoxedStrategy<event::Body> {
    prop_oneof![
        option::of(plugin())
            .prop_map(|plugin| event::Body::PluginChanged(PluginChanged { plugin })),
        text(64).prop_map(|plugin_id| event::Body::PluginRemoved(PluginRemoved { plugin_id })),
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

fn info() -> impl Strategy<Value = PluginInfo> {
    (
        (text(64), text(20), text(64), text(200), text(64)),
        (any::<bool>(), enumeration(), text(60)),
        (option::of(usage()), any::<u64>()),
        (vec(text(60), 0..6), vec(text(60), 0..6), vec(id(), 0..6)),
    )
        .prop_map(
            |(
                (id, version, name, summary, publisher),
                (enabled, state, reason),
                (usage, retry_in_ms),
                (capabilities, unapproved, channel_ids),
            )| PluginInfo {
                id,
                version,
                name,
                summary,
                publisher,
                enabled,
                state,
                reason,
                capabilities,
                unapproved,
                channel_ids,
                usage,
                retry_in_ms,
            },
        )
}

fn setting() -> impl Strategy<Value = PluginSetting> {
    (
        (text(32), text(200), enumeration()),
        (any::<bool>(), any::<bool>(), text(200), any::<u32>()),
        (-1e9..1e9_f64, -1e9..1e9_f64, 0.0..1e3_f64),
        vec(text(32), 0..5),
    )
        .prop_map(
            |(
                (key, label, kind),
                (required, is_set, value, most_chars),
                (least, most, step),
                choices,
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
            },
        )
}

/// The page of `ListPlugins`.
pub fn plugin_page() -> BoxedStrategy<response::Payload> {
    let kind = option::of(prop_oneof![
        info().prop_map(plugin_entry::Kind::Plugin),
        setting().prop_map(plugin_entry::Kind::Setting),
    ]);
    vec(kind.prop_map(|kind| PluginEntry { kind }), 0..12)
        .prop_map(|entries| response::Payload::ListPlugins(PluginPage { entries }))
        .boxed()
}
