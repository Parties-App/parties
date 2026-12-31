//! A plugin that plays music, as clients are told of it and as it is listed.

use bytes::Bytes;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    Activity, ActivityStatus, Plugin, PluginArgument, PluginInfo, PluginMessage, PluginMoment,
    PluginMomentPart, PluginOpens, PluginPart, PluginSetting, PluginSettingKind, PluginState,
    PluginText, PluginTimed, Ready, plugin_argument, plugin_text,
};

fn part(first: u8, size: u64) -> PluginPart {
    PluginPart {
        sha512: Bytes::from(vec![first; 64]),
        size,
    }
}

/// The plugin, running.
pub fn music() -> Plugin {
    Plugin {
        id: "app.parties.music".to_owned(),
        version: "1.0.0".to_owned(),
        opens: PluginOpens::Page.into(),
        face: Some(part(0xFA, 41_000)),
        assets: None,
        code: Some(part(0xC0, 900_000)),
        commands: vec!["play".to_owned(), "skip".to_owned()],
    }
}

/// What it plays for a room: a track in the middle, which stands still.
pub fn playing() -> Activity {
    let argument = |name: &str, value| PluginArgument {
        name: name.to_owned(),
        value: Some(value),
    };
    let since = PluginMoment {
        at_ms: 1_800_000_000_000,
        part: PluginMomentPart::Time.into(),
    };
    let message = PluginMessage {
        id: "playing".to_owned(),
        arguments: vec![
            argument("track", plugin_argument::Value::Text("Clouds".to_owned())),
            argument("left", plugin_argument::Value::Number(3.0)),
            argument("by", plugin_argument::Value::MemberId(12)),
            argument("since", plugin_argument::Value::Moment(since)),
        ],
    };
    Activity {
        id: 77_001,
        plugin_id: "app.parties.music".to_owned(),
        channel_id: 9,
        started_by: 12,
        status: Some(ActivityStatus {
            text: Some(PluginText {
                kind: Some(plugin_text::Kind::Message(message)),
            }),
            progress: Some(PluginTimed {
                start_ms: 1_800_000_000_000,
                end_ms: 1_800_000_200_000,
                paused_at_ms: Some(1_800_000_100_000),
            }),
        }),
    }
}

/// What a snapshot says of plugins.
pub fn ready() -> Ready {
    Ready {
        plugins: vec![music()],
        activities: vec![playing()],
        party_time_ms: 1_800_000_123_456,
        ..Ready::default()
    }
}

/// The plugin in the list, with a secret and a number to set.
pub fn listed_music() -> ListedPlugin {
    ListedPlugin {
        info: PluginInfo {
            id: "app.parties.music".to_owned(),
            version: "1.0.0".to_owned(),
            name: "Music".to_owned(),
            summary: "Music for a room".to_owned(),
            publisher: "Parties".to_owned(),
            enabled: true,
            state: PluginState::NeedsApproval.into(),
            reason: "waits for the owner".to_owned(),
            capabilities: vec!["voice-play".to_owned(), "network *".to_owned()],
            unapproved: vec!["network *".to_owned()],
            channel_ids: vec![7, 9],
            notice: "The service has terms of its own".to_owned(),
            ..PluginInfo::default()
        },
        settings: vec![
            PluginSetting {
                key: "client-secret".to_owned(),
                label: "Key of the service".to_owned(),
                hint: "The service gives you one".to_owned(),
                kind: PluginSettingKind::Secret.into(),
                required: true,
                is_set: true,
                most_chars: 200,
                ..PluginSetting::default()
            },
            PluginSetting {
                key: "volume".to_owned(),
                label: "Volume at the start".to_owned(),
                kind: PluginSettingKind::Number.into(),
                value: "50".to_owned(),
                most: 100.0,
                step: 5.0,
                ..PluginSetting::default()
            },
        ],
    }
}
