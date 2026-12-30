//! A plugin that plays music, as clients are told of it and as it is listed.

use bytes::Bytes;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    Plugin, PluginInfo, PluginOpens, PluginPart, PluginSetting, PluginSettingKind, PluginState,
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
            ..PluginInfo::default()
        },
        settings: vec![
            PluginSetting {
                key: "client-secret".to_owned(),
                label: "Key of the service".to_owned(),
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
