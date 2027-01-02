//! A plugin that plays music, as clients are told of it and as it is listed.

use bytes::Bytes;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    Activity, ActivityStatus, ChannelKind, Plugin, PluginAbility, PluginAbilityKind,
    PluginArgument, PluginChoice, PluginIncluded, PluginInfo, PluginMessage, PluginMoment,
    PluginMomentPart, PluginOpens, PluginPart, PluginReach, PluginSetting, PluginSettingKind,
    PluginState, PluginText, PluginTimed, PluginTransport, Ready, plugin_argument, plugin_text,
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
        channel_ids: vec![0x77, 0x78],
        plays_sound: true,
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

/// What it asks for: sound, which is approved, and a place in the network.
fn abilities() -> Vec<PluginAbility> {
    let reach = PluginReach {
        transport: PluginTransport::Http.into(),
        host: "example.org".to_owned(),
        below: true,
        port: 0,
    };
    vec![
        PluginAbility {
            kind: PluginAbilityKind::VoicePlay.into(),
            capability: "voice-play".to_owned(),
            approved: true,
            ..PluginAbility::default()
        },
        PluginAbility {
            kind: PluginAbilityKind::Network.into(),
            capability: "network *.example.org".to_owned(),
            network: Some(reach),
            ..PluginAbility::default()
        },
    ]
}

/// A game that comes with the server.
pub fn included_quiz() -> PluginIncluded {
    PluginIncluded {
        id: "app.parties.quiz".to_owned(),
        version: "1.2.0".to_owned(),
        name: "Quiz".to_owned(),
        summary: "Questions for a room".to_owned(),
        publisher: "Parties".to_owned(),
        size: 800_000,
        sha512: Bytes::from(vec![0xC4; 64]),
        abilities: abilities(),
        replaces_installed: true,
    }
}

/// The plugin in the list, with a secret, a number and a choice to set.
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
            abilities: abilities(),
            is_update: true,
            sha512: Bytes::from(vec![0xAB; 64]),
            folder_size: Some(0),
            works_elsewhere: true,
            channel_kinds: vec![ChannelKind::Voice.into()],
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
            PluginSetting {
                key: "start".to_owned(),
                label: "At the start".to_owned(),
                kind: PluginSettingKind::Choice.into(),
                required: true,
                is_missing: true,
                choices: vec![PluginChoice {
                    value: "queue".to_owned(),
                    label: "Play the queue".to_owned(),
                }],
                ..PluginSetting::default()
            },
        ],
    }
}
